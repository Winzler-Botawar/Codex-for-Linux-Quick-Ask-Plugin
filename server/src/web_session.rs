use super::{
    auth::{AuthContext, AuthError, AuthStore, AuthTokens},
    auth_failure, AppState,
};
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

const COOKIE: &str = "__Host-quickask";
const ATTRIBUTES: &str = "Path=/; HttpOnly; Secure; SameSite=Strict";

pub fn requested(headers: &HeaderMap) -> bool {
    headers.get("x-quick-ask-web").is_some_and(|v| v == "1")
}

fn same_origin(headers: &HeaderMap) -> bool {
    let origin = headers.get(header::ORIGIN);
    let site = headers.get("sec-fetch-site");
    // Browsers may omit Origin on GET, but provide Fetch Metadata instead.
    (origin.is_some() || site.is_some())
        && origin.is_none_or(|v| v == "https://quickask.app")
        && site.is_none_or(|v| v == "same-origin")
}

const RELAY: &str = "https://api.quickask.app";

fn relay_request(headers: &HeaderMap, path: &str) -> bool {
    headers.get(header::ORIGIN).is_some_and(|v| v == RELAY)
        && headers
            .get("sec-fetch-site")
            .is_none_or(|v| v == "same-site")
        && (matches!(
            path,
            "/v1/auth/session"
                | "/v1/models"
                | "/v1/api-keys"
                | "/v1/usage"
                | "/v1/balance"
                | "/v1/billing/topups"
        ) || path.starts_with("/v1/api-keys/")
            || path.starts_with("/v1/billing/topups/"))
}

// Only the relay UI can read these responses across origins. The session
// cookie remains host-only on quickask.app. Leave desktop API CORS unchanged.
pub async fn relay_cors(req: Request, next: Next) -> Response {
    let relay = relay_request(req.headers(), req.uri().path())
        && (requested(req.headers()) || req.method() == axum::http::Method::OPTIONS);
    let mut response = next.run(req).await;
    if relay {
        let headers = response.headers_mut();
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static(RELAY),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
            HeaderValue::from_static("true"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, DELETE"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static(
                "content-type, idempotency-key, x-quick-ask-web, x-quick-ask-account",
            ),
        );
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
    }
    response
}

pub async fn guard(req: Request, next: Next) -> Response {
    if !requested(req.headers()) {
        return next.run(req).await;
    }
    if !same_origin(req.headers()) && !relay_request(req.headers(), req.uri().path()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|item| item.trim().split_once('='))
        .find_map(|(key, value)| (key == COOKIE && !value.is_empty()).then_some(value))
}

pub fn signed_in(headers: &HeaderMap, status: StatusCode, tokens: AuthTokens) -> Response {
    if !requested(headers) {
        return (status, Json(tokens)).into_response();
    }
    let value = format!("{COOKIE}={}; {ATTRIBUTES}", tokens.refresh_token);
    (
        status,
        [(header::SET_COOKIE, value)],
        Json(json!({"account":tokens.account})),
    )
        .into_response()
}

pub async fn restore(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !requested(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(token) = cookie(&headers) else {
        return StatusCode::NO_CONTENT.into_response();
    };
    match state.auth.web_session(token) {
        Ok(Some((account, _))) => Json(json!({"account":account})).into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => auth_failure(error),
    }
}

pub fn authenticate(
    store: &AuthStore,
    headers: &HeaderMap,
) -> Result<Option<AuthContext>, AuthError> {
    if !requested(headers) {
        return store.authenticate(headers);
    }
    let session = cookie(headers)
        .map(|token| store.web_session(token))
        .transpose()?
        .flatten();
    let (_, auth) = session.ok_or_else(|| AuthError {
        status: StatusCode::UNAUTHORIZED,
        code: "invalid_token",
        message: "登录已过期，请重新登录".into(),
        action: "login",
    })?;
    // Do not apply a stale tab's key operations to a different signed-in account.
    if headers
        .get("x-quick-ask-account")
        .is_none_or(|id| id != auth.user_id.as_str())
    {
        return Err(AuthError {
            status: StatusCode::CONFLICT,
            code: "account_changed",
            message: "账户已切换，请刷新页面".into(),
            action: "retry",
        });
    }
    Ok(Some(auth))
}

pub fn logout(store: &AuthStore, headers: &HeaderMap) -> Response {
    if let Some(token) = cookie(headers) {
        if let Err(error) = store.end_web_session(token) {
            return auth_failure(error);
        }
    }
    let clear = format!("{COOKIE}=; Max-Age=0; {ATTRIBUTES}");
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, clear)]).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::RegistrationResult;

    #[test]
    fn browser_credentials_are_host_only_and_revocable() {
        let store = AuthStore::open(":memory:", true, false, None).unwrap();
        let RegistrationResult::Immediate(tokens) =
            store.register("web@example.org", "test-password").unwrap()
        else {
            panic!()
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-quick-ask-web", HeaderValue::from_static("1"));
        headers.insert("x-quick-ask-account", tokens.account.id.parse().unwrap());
        let legacy = signed_in(&HeaderMap::new(), StatusCode::OK, tokens.clone());
        assert!(legacy.headers().get(header::SET_COOKIE).is_none());
        let response = signed_in(&headers, StatusCode::OK, tokens);
        let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.starts_with("__Host-quickask=") && cookie.ends_with(ATTRIBUTES));
        headers.insert(
            header::COOKIE,
            cookie.split(';').next().unwrap().parse().unwrap(),
        );
        for _ in 0..2 {
            assert!(authenticate(&store, &headers)
                .unwrap()
                .unwrap()
                .session_id
                .is_some());
        }
        headers.insert("x-quick-ask-account", HeaderValue::from_static("other"));
        assert_eq!(
            authenticate(&store, &headers).unwrap_err().status,
            StatusCode::CONFLICT
        );
        let response = logout(&store, &headers);
        assert!(response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0"));
        assert_eq!(
            authenticate(&store, &headers).unwrap_err().status,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn only_the_relay_ui_can_use_the_web_session_for_key_management() {
        let mut h = HeaderMap::new();
        h.insert(header::ORIGIN, HeaderValue::from_static(RELAY));
        h.insert("sec-fetch-site", HeaderValue::from_static("same-site"));
        for path in [
            "/v1/auth/session",
            "/v1/api-keys",
            "/v1/api-keys/key_1",
            "/v1/usage",
            "/v1/models",
        ] {
            assert!(relay_request(&h, path));
        }
        for path in [
            "/v1/auth/register",
            "/v1/auth/logout",
            "/v1/auth/login",
            "/v1/quick-ask",
        ] {
            assert!(!relay_request(&h, path));
        }
        h.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://other.quickask.app"),
        );
        assert!(!relay_request(&h, "/v1/api-keys"));
    }

    #[test]
    fn browser_origin_is_checked_even_for_same_site_subdomains() {
        let mut headers = HeaderMap::new();
        assert!(!same_origin(&headers));
        headers.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        assert!(same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://other.quickask.app"),
        );
        assert!(!same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://quickask.app"),
        );
        assert!(same_origin(&headers));
        headers.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(!same_origin(&headers));
    }
}
