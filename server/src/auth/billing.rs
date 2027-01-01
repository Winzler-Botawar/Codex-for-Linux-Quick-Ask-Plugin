use super::*;
use crate::{auth_failure, AppState};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub const DEFAULT_CURRENCY: &str = "CNY";

#[derive(Debug, Clone, Deserialize)]
pub struct TopUpRequest {
    pub amount: u64,
    pub currency: String,
    pub payment_provider: String,
    #[serde(default)]
    pub return_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopUpOrder {
    pub id: String,
    pub amount: u64,
    pub currency: String,
    pub payment_provider: String,
    pub status: String,
    pub checkout_url: Option<String>,
    pub created_at: String,
    pub paid_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Balance {
    pub currency: String,
    pub available: u64,
    pub reserved: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct Checkout {
    pub url: Option<String>,
    pub payload: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PaymentSettlement {
    pub order_id: String,
    pub already_processed: bool,
}

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS wallets (
          user_id TEXT NOT NULL REFERENCES users(id),
          currency TEXT NOT NULL,
          available INTEGER NOT NULL DEFAULT 0 CHECK(available >= 0),
          reserved INTEGER NOT NULL DEFAULT 0 CHECK(reserved >= 0),
          updated_at TEXT NOT NULL,
          PRIMARY KEY(user_id, currency)
        );
        CREATE TABLE IF NOT EXISTS topup_orders (
          id TEXT PRIMARY KEY,
          user_id TEXT NOT NULL REFERENCES users(id),
          idempotency_key TEXT NOT NULL,
          payment_provider TEXT NOT NULL,
          amount INTEGER NOT NULL CHECK(amount > 0),
          currency TEXT NOT NULL,
          status TEXT NOT NULL,
          provider_order_id TEXT,
          checkout_url TEXT,
          checkout_payload TEXT,
          return_url TEXT,
          created_at TEXT NOT NULL,
          paid_at TEXT,
          UNIQUE(user_id, idempotency_key)
        );
        CREATE INDEX IF NOT EXISTS topup_orders_owner_idx ON topup_orders(user_id, created_at DESC);
        CREATE TABLE IF NOT EXISTS payment_events (
          provider TEXT NOT NULL,
          event_id TEXT NOT NULL,
          received_at TEXT NOT NULL,
          PRIMARY KEY(provider, event_id)
        );
        CREATE TABLE IF NOT EXISTS wallet_ledger (
          id TEXT PRIMARY KEY,
          user_id TEXT NOT NULL REFERENCES users(id),
          currency TEXT NOT NULL,
          amount INTEGER NOT NULL,
          kind TEXT NOT NULL,
          reference TEXT NOT NULL UNIQUE,
          created_at TEXT NOT NULL,
          metadata_json TEXT NOT NULL DEFAULT '{}'
        );
        CREATE TABLE IF NOT EXISTS request_reservations (
          request_id TEXT PRIMARY KEY,
          user_id TEXT NOT NULL REFERENCES users(id),
          currency TEXT NOT NULL,
          reserved INTEGER NOT NULL CHECK(reserved >= 0),
          charged INTEGER NOT NULL DEFAULT 0 CHECK(charged >= 0),
          status TEXT NOT NULL,
          created_at TEXT NOT NULL,
          settled_at TEXT
        );
        CREATE INDEX IF NOT EXISTS wallet_ledger_owner_idx ON wallet_ledger(user_id, created_at DESC);
        "#,
    )
}

fn insufficient_balance() -> AuthError {
    AuthError {
        status: StatusCode::PAYMENT_REQUIRED,
        code: "insufficient_balance",
        message: "余额不足，请先充值".into(),
        action: "top_up",
    }
}

fn clean_currency(value: &str) -> Result<String, AuthError> {
    let value = value.trim().to_uppercase();
    if value != DEFAULT_CURRENCY {
        return Err(AuthError::bad(
            "unsupported_currency",
            "当前仅支持 CNY",
            "none",
        ));
    }
    Ok(value)
}

fn clean_provider(value: &str) -> Result<String, AuthError> {
    let value = value.trim().to_lowercase();
    if !matches!(value.as_str(), "wechat" | "alipay") {
        return Err(AuthError::bad(
            "unsupported_payment_provider",
            "当前仅支持微信支付和支付宝",
            "choose_payment_provider",
        ));
    }
    Ok(value)
}

fn order_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TopUpOrder> {
    Ok(TopUpOrder {
        id: row.get(0)?,
        amount: row.get::<_, i64>(1)?.max(0) as u64,
        currency: row.get(2)?,
        payment_provider: row.get(3)?,
        status: row.get(4)?,
        checkout_url: row.get(5)?,
        created_at: row.get(6)?,
        paid_at: row.get(7)?,
    })
}

impl AuthStore {
    pub fn create_topup(
        &self,
        user_id: &str,
        amount: u64,
        currency: &str,
        provider: &str,
        idempotency_key: &str,
        return_url: Option<&str>,
    ) -> Result<TopUpOrder, AuthError> {
        if !(1..=10_000_000).contains(&amount) {
            return Err(AuthError::bad(
                "invalid_amount",
                "充值金额必须在 1 分到 10000000 分之间",
                "none",
            ));
        }
        let currency = clean_currency(currency)?;
        let provider = clean_provider(provider)?;
        let key = idempotency_key.trim();
        if key.is_empty() || key.len() > 200 {
            return Err(AuthError::bad(
                "invalid_idempotency_key",
                "缺少有效的幂等键",
                "retry",
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR IGNORE INTO topup_orders(id,user_id,idempotency_key,payment_provider,amount,currency,status,return_url,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,'pending',?7,?8)",
            params![
                format!("topup_{}", Uuid::new_v4().simple()),
                user_id,
                key,
                provider,
                amount as i64,
                currency,
                return_url,
                now
            ],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法创建", "retry"))?;
        conn.query_row(
            "SELECT id,amount,currency,payment_provider,status,checkout_url,created_at,paid_at
             FROM topup_orders WHERE user_id=?1 AND idempotency_key=?2",
            params![user_id, key],
            order_from_row,
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))
    }

    pub fn attach_checkout(
        &self,
        order_id: &str,
        user_id: &str,
        checkout: &Checkout,
    ) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法更新", "retry"))?;
        conn.execute(
            "UPDATE topup_orders SET checkout_url=?1, checkout_payload=?2 WHERE id=?3 AND user_id=?4 AND status='pending'",
            params![checkout.url, checkout.payload, order_id, user_id],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法更新", "retry"))?;
        Ok(())
    }

    pub fn topup(&self, user_id: &str, order_id: &str) -> Result<TopUpOrder, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?;
        conn.query_row(
            "SELECT id,amount,currency,payment_provider,status,checkout_url,created_at,paid_at
             FROM topup_orders WHERE id=?1 AND user_id=?2",
            params![order_id, user_id],
            order_from_row,
        )
        .optional()
        .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?
        .ok_or_else(|| AuthError {
            status: StatusCode::NOT_FOUND,
            code: "topup_not_found",
            message: "充值订单不存在".into(),
            action: "none",
        })
    }

    pub fn list_topups(&self, user_id: &str) -> Result<Vec<TopUpOrder>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?;
        let mut statement = conn
            .prepare(
                "SELECT id,amount,currency,payment_provider,status,checkout_url,created_at,paid_at
                 FROM topup_orders WHERE user_id=?1 ORDER BY created_at DESC LIMIT 50",
            )
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?;
        let rows = statement
            .query_map(params![user_id], order_from_row)
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?;
        Ok(rows)
    }

    pub fn checkout_payload(
        &self,
        user_id: &str,
        order_id: &str,
    ) -> Result<Option<(String, serde_json::Value)>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付页面暂时无法读取", "retry"))?;
        let row = conn.query_row(
            "SELECT payment_provider,checkout_payload FROM topup_orders WHERE id=?1 AND user_id=?2",
            params![order_id, user_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
        )
        .optional()
        .map_err(|_| AuthError::bad("billing_unavailable", "支付页面暂时无法读取", "retry"))?;
        Ok(row.and_then(|(provider, payload)| {
            payload.and_then(|value| {
                serde_json::from_str(&value)
                    .ok()
                    .map(|json| (provider, json))
            })
        }))
    }

    pub fn credit_topup(
        &self,
        provider: &str,
        event_id: &str,
        order_id: &str,
        provider_order_id: Option<&str>,
        amount: u64,
        currency: &str,
    ) -> Result<PaymentSettlement, AuthError> {
        let currency = clean_currency(currency)?;
        let provider = clean_provider(provider)?;
        if event_id.trim().is_empty() || event_id.len() > 300 {
            return Err(AuthError::bad(
                "invalid_payment_event",
                "支付回调缺少事件编号",
                "retry",
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let tx = conn
            .unchecked_transaction()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO payment_events(provider,event_id,received_at) VALUES(?1,?2,?3)",
                params![provider, event_id, Utc::now().to_rfc3339()],
            )
            .map_err(|_| AuthError::bad("billing_unavailable", "支付回调暂时无法处理", "retry"))?;
        if inserted == 0 {
            return Ok(PaymentSettlement {
                order_id: order_id.into(),
                already_processed: true,
            });
        }
        let row = tx
            .query_row(
                "SELECT user_id,amount,currency,status FROM topup_orders WHERE id=?1 AND payment_provider=?2",
                params![order_id, provider],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?)),
            )
            .optional()
            .map_err(|_| AuthError::bad("billing_unavailable", "支付订单暂时无法读取", "retry"))?
            .ok_or_else(|| AuthError {
                status: StatusCode::NOT_FOUND,
                code: "topup_not_found",
                message: "充值订单不存在".into(),
                action: "none",
            })?;
        if row.1 != amount as i64 || row.2 != currency {
            return Err(AuthError::bad(
                "payment_amount_mismatch",
                "支付金额或币种与订单不一致",
                "contact_support",
            ));
        }
        if row.3 == "paid" {
            tx.commit().ok();
            return Ok(PaymentSettlement {
                order_id: order_id.into(),
                already_processed: true,
            });
        }
        if row.3 != "pending" {
            return Err(AuthError::bad(
                "topup_not_payable",
                "充值订单当前不可入账",
                "contact_support",
            ));
        }
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO wallets(user_id,currency,available,reserved,updated_at) VALUES(?1,?2,0,0,?3)
             ON CONFLICT(user_id,currency) DO NOTHING",
            params![row.0, currency, now],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        tx.execute(
            "UPDATE wallets SET available=available+?1,updated_at=?2 WHERE user_id=?3 AND currency=?4",
            params![amount as i64, now, row.0, currency],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额入账失败", "retry"))?;
        tx.execute(
            "UPDATE topup_orders SET status='paid',provider_order_id=?1,paid_at=?2 WHERE id=?3",
            params![provider_order_id, now, order_id],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "充值订单更新失败", "retry"))?;
        tx.execute(
            "INSERT INTO wallet_ledger(id,user_id,currency,amount,kind,reference,created_at,metadata_json)
             VALUES(?1,?2,?3,?4,'topup',?5,?6,?7)",
            params![
                format!("led_{}", Uuid::new_v4().simple()),
                row.0,
                currency,
                amount as i64,
                format!("topup:{order_id}"),
                now,
                json!({"provider": provider, "event_id": event_id}).to_string()
            ],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "充值流水写入失败", "retry"))?;
        tx.commit()
            .map_err(|_| AuthError::bad("billing_unavailable", "充值事务提交失败", "retry"))?;
        Ok(PaymentSettlement {
            order_id: order_id.into(),
            already_processed: false,
        })
    }

    pub fn reserve_request(
        &self,
        user_id: &str,
        request_id: &str,
        amount: u64,
        currency: &str,
    ) -> Result<(), AuthError> {
        let currency = clean_currency(currency)?;
        let conn = self.conn.lock().map_err(|_| insufficient_balance())?;
        let tx = conn
            .unchecked_transaction()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO wallets(user_id,currency,available,reserved,updated_at) VALUES(?1,?2,0,0,?3)
             ON CONFLICT(user_id,currency) DO NOTHING",
            params![user_id, currency, now],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let available: i64 = tx
            .query_row(
                "SELECT available FROM wallets WHERE user_id=?1 AND currency=?2",
                params![user_id, currency],
                |row| row.get(0),
            )
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        if available < amount as i64 {
            return Err(insufficient_balance());
        }
        tx.execute(
            "UPDATE wallets SET available=available-?1,reserved=reserved+?1,updated_at=?2 WHERE user_id=?3 AND currency=?4",
            params![amount as i64, now, user_id, currency],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额冻结失败", "retry"))?;
        tx.execute(
            "INSERT INTO request_reservations(request_id,user_id,currency,reserved,status,created_at)
             VALUES(?1,?2,?3,?4,'reserved',?5)",
            params![request_id, user_id, currency, amount as i64, now],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额冻结失败", "retry"))?;
        tx.execute(
            "INSERT INTO wallet_ledger(id,user_id,currency,amount,kind,reference,created_at)
             VALUES(?1,?2,?3,?4,'reserve',?5,?6)",
            params![
                format!("led_{}", Uuid::new_v4().simple()),
                user_id,
                currency,
                -(amount as i64),
                format!("reserve:{request_id}"),
                now
            ],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额流水写入失败", "retry"))?;
        tx.commit()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额事务提交失败", "retry"))
    }

    pub fn settle_request(&self, request_id: &str, charge: u64) -> Result<(), AuthError> {
        self.finish_request(request_id, Some(charge))
    }

    pub fn release_request(&self, request_id: &str) -> Result<(), AuthError> {
        self.finish_request(request_id, None)
    }

    fn finish_request(&self, request_id: &str, charge: Option<u64>) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let tx = conn
            .unchecked_transaction()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let row = tx
            .query_row(
                "SELECT user_id,currency,reserved,status FROM request_reservations WHERE request_id=?1",
                params![request_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?)),
            )
            .optional()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let Some((user_id, currency, reserved, status)) = row else {
            return Ok(());
        };
        if status != "reserved" {
            return Ok(());
        }
        let reserved = reserved.max(0) as u64;
        let charge = charge.unwrap_or(0).min(reserved);
        let release = reserved - charge;
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE wallets SET reserved=reserved-?1,available=available+?2,updated_at=?3 WHERE user_id=?4 AND currency=?5",
            params![reserved as i64, release as i64, now, user_id, currency],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额结算失败", "retry"))?;
        tx.execute(
            "UPDATE request_reservations SET charged=?1,status='settled',settled_at=?2 WHERE request_id=?3",
            params![charge as i64, now, request_id],
        )
        .map_err(|_| AuthError::bad("billing_unavailable", "余额结算失败", "retry"))?;
        if charge > 0 {
            tx.execute(
                "INSERT INTO wallet_ledger(id,user_id,currency,amount,kind,reference,created_at)
                 VALUES(?1,?2,?3,?4,'usage',?5,?6)",
                params![
                    format!("led_{}", Uuid::new_v4().simple()),
                    user_id,
                    currency,
                    -(charge as i64),
                    format!("usage:{request_id}"),
                    now
                ],
            )
            .map_err(|_| AuthError::bad("billing_unavailable", "余额流水写入失败", "retry"))?;
        }
        if release > 0 {
            tx.execute(
                "INSERT INTO wallet_ledger(id,user_id,currency,amount,kind,reference,created_at)
                 VALUES(?1,?2,?3,?4,'release',?5,?6)",
                params![
                    format!("led_{}", Uuid::new_v4().simple()),
                    user_id,
                    currency,
                    release as i64,
                    format!("release:{request_id}"),
                    now
                ],
            )
            .map_err(|_| AuthError::bad("billing_unavailable", "余额流水写入失败", "retry"))?;
        }
        tx.commit()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额事务提交失败", "retry"))
    }

    pub fn balance(&self, user_id: &str, currency: &str) -> Result<Balance, AuthError> {
        let currency = clean_currency(currency)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?;
        let row = conn
            .query_row(
                "SELECT available,reserved FROM wallets WHERE user_id=?1 AND currency=?2",
                params![user_id, currency],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|_| AuthError::bad("billing_unavailable", "余额服务暂时不可用", "retry"))?
            .unwrap_or((0, 0));
        let available = row.0.max(0) as u64;
        let reserved = row.1.max(0) as u64;
        Ok(Balance {
            currency,
            available,
            reserved,
            total: available + reserved,
        })
    }
}

pub async fn get_balance(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match crate::web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return auth_failure(AuthError::unauthorized(
                "authentication_required",
                "请先登录",
            ))
        }
        Err(error) => return auth_failure(error),
    };
    if state.new_api_use_balance {
        let Some(client) = state.new_api.as_ref() else {
            return auth_failure(AuthError {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "new_api_unavailable",
                message: "New API 账户服务尚未配置".into(),
                action: "retry",
            });
        };
        let Some((_, token)) = state.auth.get_new_api_binding(&auth.user_id).ok().flatten() else {
            return auth_failure(AuthError {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "new_api_unavailable",
                message: "用户的 New API 账户尚未完成同步".into(),
                action: "retry",
            });
        };
        return match client.token_usage(&token).await {
            Ok(data) => {
                let available = data
                    .get("total_available")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or_default()
                    .max(0) as u64;
                let used = data
                    .get("total_used")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or_default()
                    .max(0) as u64;
                Json(Balance {
                    currency: DEFAULT_CURRENCY.to_string(),
                    available,
                    reserved: 0,
                    total: available.saturating_add(used),
                })
                .into_response()
            }
            Err(error) => auth_failure(error),
        };
    }
    match state.auth.balance(&auth.user_id, DEFAULT_CURRENCY) {
        Ok(balance) => Json(balance).into_response(),
        Err(error) => auth_failure(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::RegistrationResult;

    fn store_and_user() -> (AuthStore, String) {
        let store = AuthStore::open(":memory:", true, false, None).unwrap();
        let user_id = match store.register("billing@example.org", "test-pass").unwrap() {
            RegistrationResult::Immediate(tokens) => tokens.account.id,
            RegistrationResult::Pending(_) => panic!("confirmation should be disabled"),
        };
        (store, user_id)
    }

    #[test]
    fn topup_is_idempotent_and_usage_settlement_releases_reserve() {
        let (store, user_id) = store_and_user();
        let order = store
            .create_topup(&user_id, 1_000, "CNY", "wechat", "checkout-1", None)
            .unwrap();
        let first = store
            .credit_topup(
                "wechat",
                "event-1",
                &order.id,
                Some("wx-trade-1"),
                1_000,
                "CNY",
            )
            .unwrap();
        assert!(!first.already_processed);
        let duplicate = store
            .credit_topup(
                "wechat",
                "event-1",
                &order.id,
                Some("wx-trade-1"),
                1_000,
                "CNY",
            )
            .unwrap();
        assert!(duplicate.already_processed);
        assert_eq!(store.balance(&user_id, "CNY").unwrap().available, 1_000);

        store
            .reserve_request(&user_id, "req-1", 400, "CNY")
            .unwrap();
        let reserved = store.balance(&user_id, "CNY").unwrap();
        assert_eq!(reserved.available, 600);
        assert_eq!(reserved.reserved, 400);
        store.settle_request("req-1", 250).unwrap();
        let settled = store.balance(&user_id, "CNY").unwrap();
        assert_eq!(settled.available, 750);
        assert_eq!(settled.reserved, 0);
        store.release_request("req-1").unwrap();
        assert_eq!(store.balance(&user_id, "CNY").unwrap().available, 750);
    }

    #[test]
    fn reservation_requires_sufficient_balance() {
        let (store, user_id) = store_and_user();
        let error = store
            .reserve_request(&user_id, "req-2", 1, "CNY")
            .unwrap_err();
        assert_eq!(error.status, StatusCode::PAYMENT_REQUIRED);
        assert_eq!(error.code, "insufficient_balance");
    }
}
