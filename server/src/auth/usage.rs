use super::*;
use crate::{auth_failure, web_session, AppState, RequestStatus, Usage};
use axum::{
    extract::{Query, State},
    response::{IntoResponse, Response},
    Json,
};
use chrono::DateTime;
use serde_json::{json, Value};

pub(super) fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS relay_usage(
        request_id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id),
        model TEXT NOT NULL, started INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
        status TEXT NOT NULL, input_tokens INTEGER NOT NULL, output_tokens INTEGER NOT NULL,
        billed_amount INTEGER NOT NULL DEFAULT 0, currency TEXT NOT NULL DEFAULT 'CNY'
    );
    CREATE INDEX IF NOT EXISTS relay_usage_owner ON relay_usage(user_id,started DESC);
    CREATE INDEX IF NOT EXISTS relay_usage_time ON relay_usage(started);",
    )?;
    let _ = conn.execute(
        "ALTER TABLE relay_usage ADD COLUMN billed_amount INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE relay_usage ADD COLUMN currency TEXT NOT NULL DEFAULT 'CNY'",
        [],
    );
    Ok(())
}

#[derive(Default, serde::Deserialize)]
pub struct Filters {
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    model: Option<String>,
    status: Option<String>,
    #[serde(default)]
    page: u32,
}

pub async fn report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(filters): Query<Filters>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) if auth.session_id.is_some() => auth,
        Ok(_) => {
            return auth_failure(AuthError::unauthorized(
                "session_required",
                "请先登录以查看用量",
            ))
        }
        Err(e) => return auth_failure(e),
    };
    match state.auth.usage_report(&auth.user_id, &filters) {
        Ok(body) => ([("cache-control", "private, no-store")], Json(body)).into_response(),
        Err(e) => auth_failure(e),
    }
}

fn since() -> i64 {
    (Utc::now() - Duration::days(30)).timestamp_millis()
}

impl AuthStore {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_usage(
        &self,
        owner: &str,
        id: &str,
        model: &str,
        start: DateTime<Utc>,
        finish: DateTime<Utc>,
        status: RequestStatus,
        usage: &Usage,
    ) -> rusqlite::Result<()> {
        let label = match status {
            RequestStatus::Completed => "completed",
            RequestStatus::Cancelled => "cancelled",
            RequestStatus::Timeout => "timeout",
            _ => "failed",
        };
        let conn = self
            .conn
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        conn.execute("INSERT INTO relay_usage(request_id,user_id,model,started,duration_ms,status,input_tokens,output_tokens,billed_amount,currency)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(request_id) DO NOTHING",
            params![id,owner,model,start.timestamp_millis(),(finish-start).num_milliseconds().max(0),label,usage.input_tokens,usage.output_tokens,usage.billed_amount,usage.currency])?;
        Ok(())
    }

    pub(crate) fn purge_usage(&self) -> rusqlite::Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        conn.execute(
            "DELETE FROM relay_usage WHERE started < ?1",
            params![since()],
        )
    }

    fn usage_report(&self, owner: &str, filters: &Filters) -> Result<Value, AuthError> {
        let min = since();
        let start = filters.from.map_or(min, |t| t.timestamp_millis().max(min));
        let end = filters.to.map_or_else(
            || Utc::now().timestamp_millis() + 1,
            |t| t.timestamp_millis(),
        );
        let offset = i64::from(filters.page.saturating_sub(1)) * 10;
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "用量暂不可用", "retry"))?;
        let predicate = "FROM relay_usage WHERE user_id=?1 AND started>=?2 AND started<?3 AND (?4 IS NULL OR model=?4) AND (?5 IS NULL OR status=?5)";
        let mut stmt = conn
            .prepare(&format!(
                "SELECT date(started / 1000, 'unixepoch','+8 hours'), model,
            COUNT(*),SUM(status='completed'),SUM(input_tokens),SUM(output_tokens),SUM(duration_ms),SUM(billed_amount)
            {predicate} GROUP BY 1,2 ORDER BY 1,2"
            ))
            .map_err(db_auth)?;
        let mut rows = stmt
            .query(params![owner, start, end, filters.model, filters.status])
            .map_err(db_auth)?;
        let (mut requests, mut input, mut output, mut success) = (0i64, 0i64, 0i64, 0i64);
        let mut daily = Vec::new();
        while let Some(row) = rows.next().map_err(db_auth)? {
            let day: String = row.get(0).map_err(db_auth)?;
            let model: String = row.get(1).map_err(db_auth)?;
            let count: i64 = row.get(2).map_err(db_auth)?;
            let ok: i64 = row.get(3).map_err(db_auth)?;
            let inc: i64 = row.get(4).map_err(db_auth)?;
            let out: i64 = row.get(5).map_err(db_auth)?;
            let ms: i64 = row.get(6).map_err(db_auth)?;
            let billed: i64 = row.get(7).map_err(db_auth)?;
            requests += count;
            input += inc;
            output += out;
            success += ok;
            daily.push(json!({"day":day,"model":model,"requests":count,"success":ok,"input":inc,"output":out,"duration_ms":ms,"billed_amount":billed}));
        }
        let mut items = conn
            .prepare(&format!(
                "SELECT request_id,model,started,duration_ms,status,input_tokens,output_tokens,billed_amount,currency
          {predicate} ORDER BY started DESC,request_id DESC LIMIT 10 OFFSET ?6"
            ))
            .map_err(db_auth)?;
        let logs=items.query_map(params![owner,start,end,filters.model,filters.status,offset],|row| Ok(json!({
            "id":row.get::<_,String>(0)?, "model":row.get::<_,String>(1)?, "time":row.get::<_,i64>(2)?,
            "duration_ms":row.get::<_,i64>(3)?, "status":row.get::<_,String>(4)?,
            "input":row.get::<_,i64>(5)?, "output":row.get::<_,i64>(6)?,
            "billed_amount":row.get::<_,i64>(7)?, "currency":row.get::<_,String>(8)?
        }))).map_err(db_auth)?.collect::<Result<Vec<_>,_>>().map_err(db_auth)?;
        Ok(
            json!({"requests":requests,"success":success,"input_tokens":input,"output_tokens":output,
            "currency":"CNY","billed_amount":daily.iter().filter_map(|row| row.get("billed_amount").and_then(Value::as_i64)).sum::<i64>(),"daily":daily,"logs":logs}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usage_is_per_account_paginated_and_content_free() {
        let store = AuthStore::open(":memory:", true, false, None).unwrap();
        let new_user = |email| match store.register(email, "test-pass").unwrap() {
            RegistrationResult::Immediate(tokens) => tokens.account.id,
            _ => panic!(),
        };
        let a = new_user("alice@example.org");
        let b = new_user("bob@example.org");
        let now = Utc::now();
        let usage = Usage {
            input_tokens: 4,
            output_tokens: 9,
            image_tokens: None,
            billed_amount: 0,
            currency: "CNY".into(),
        };
        for n in 0..12 {
            store
                .record_usage(
                    &a,
                    &format!("req_{n}"),
                    "test-model",
                    now - Duration::seconds(n),
                    now,
                    RequestStatus::Completed,
                    &usage,
                )
                .unwrap();
        }
        store
            .record_usage(
                &a,
                "req_0",
                "test-model",
                now,
                now,
                RequestStatus::Failed,
                &usage,
            )
            .unwrap();
        store
            .record_usage(
                &a,
                "old",
                "test-model",
                now - Duration::days(31),
                now,
                RequestStatus::Failed,
                &usage,
            )
            .unwrap();
        let result = store.usage_report(&a, &Filters::default()).unwrap();
        assert_eq!(result["success"], 12);
        assert_eq!(result["input_tokens"], 48);
        assert_eq!(result["logs"].as_array().unwrap().len(), 10);
        assert!(!result.to_string().contains("alice"));
        assert_eq!(
            store
                .usage_report(
                    &a,
                    &Filters {
                        page: 2,
                        ..Default::default()
                    }
                )
                .unwrap()["logs"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            store.usage_report(&b, &Filters::default()).unwrap()["requests"],
            0
        );
        assert_eq!(
            store
                .usage_report(
                    &a,
                    &Filters {
                        status: Some("failed".into()),
                        ..Default::default()
                    }
                )
                .unwrap()["requests"],
            0
        );
        assert_eq!(store.purge_usage().unwrap(), 1);
    }
}
