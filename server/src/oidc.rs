use crate::AppState;
use axum::{
    extract::{Form, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, sync::Arc};
use tokio::sync::Mutex;
use url::Url;

const CODE_TTL_SECONDS: i64 = 300;
const TOKEN_TTL_SECONDS: i64 = 3600;

#[derive(Clone)]
pub struct OidcService {
    pub issuer: String,
    pub client_id: String,
    client_secret: String,
    /// Comma-separated allow-list of redirect URIs. The New API dashboard and
    /// the public API host both use the same OIDC client, so more than one
    /// callback must be accepted.
    redirect_uris: Vec<String>,
    key_id: String,
    signing_key: Arc<EncodingKey>,
    jwks: Value,
    codes: Arc<Mutex<HashMap<String, AuthorizationCode>>>,
    tokens: Arc<Mutex<HashMap<String, OidcToken>>>,
}

#[derive(Clone)]
struct AuthorizationCode {
    user_id: String,
    email: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: Option<String>,
    scope: String,
    nonce: Option<String>,
    expires_at: i64,
}

#[derive(Clone)]
struct OidcToken {
    user_id: String,
    email: String,
    expires_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct AuthorizeQuery {
    response_type: String,
    client_id: String,
    redirect_uri: String,
    #[serde(default = "default_scope")]
    scope: String,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    nonce: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TokenRequest {
    grant_type: String,
    code: String,
    redirect_uri: String,
    client_id: String,
    client_secret: Option<String>,
    code_verifier: Option<String>,
}

#[derive(Debug, Serialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: String,
    exp: i64,
    iat: i64,
    email: String,
    email_verified: bool,
    preferred_username: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
}

fn default_scope() -> String {
    "openid profile email".into()
}

fn random_token(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
}

fn pkce_digest(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|item| item.trim().split_once('='))
        .find_map(|(key, value)| (key == "__Host-quickask" && !value.is_empty()).then_some(value))
}

impl OidcService {
    pub fn from_env() -> Result<Option<Self>, String> {
        let Some(issuer) = std::env::var("OIDC_ISSUER")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(None);
        };
        let client_id =
            std::env::var("OIDC_CLIENT_ID").map_err(|_| "OIDC_CLIENT_ID 未配置".to_string())?;
        let client_secret = std::env::var("OIDC_CLIENT_SECRET")
            .map_err(|_| "OIDC_CLIENT_SECRET 未配置".to_string())?;
        let redirect_uris = std::env::var("OIDC_REDIRECT_URI")
            .map_err(|_| "OIDC_REDIRECT_URI 未配置".to_string())?;
        let redirect_uris: Vec<String> = redirect_uris
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if redirect_uris.is_empty() {
            return Err("OIDC_REDIRECT_URI 未配置有效回调地址".to_string());
        }
        let key_path = std::env::var("OIDC_PRIVATE_KEY_PATH")
            .map_err(|_| "OIDC_PRIVATE_KEY_PATH 未配置".to_string())?;
        let key_pem =
            fs::read(&key_path).map_err(|error| format!("读取 OIDC 私钥失败: {error}"))?;
        let signing_key = EncodingKey::from_rsa_pem(&key_pem)
            .map_err(|error| format!("OIDC 私钥格式无效: {error}"))?;
        let key_id = std::env::var("OIDC_KEY_ID").unwrap_or_else(|_| "quickask-oidc-1".into());
        let modulus = std::env::var("OIDC_JWK_N").map_err(|_| "OIDC_JWK_N 未配置".to_string())?;
        let exponent = std::env::var("OIDC_JWK_E").unwrap_or_else(|_| "AQAB".into());
        let jwks = json!({
            "keys": [{
                "kty": "RSA",
                "use": "sig",
                "alg": "RS256",
                "kid": key_id,
                "n": modulus,
                "e": exponent
            }]
        });
        Ok(Some(Self {
            issuer: issuer.trim_end_matches('/').to_string(),
            client_id,
            client_secret,
            redirect_uris,
            key_id,
            signing_key: Arc::new(signing_key),
            jwks,
            codes: Default::default(),
            tokens: Default::default(),
        }))
    }

    fn invalid(message: &str) -> Response {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid_request","error_description":message})),
        )
            .into_response()
    }

    fn callback_error(query: &AuthorizeQuery, error: &str, description: &str) -> Response {
        let Ok(mut redirect) = Url::parse(&query.redirect_uri) else {
            return Self::invalid(description);
        };
        redirect
            .query_pairs_mut()
            .append_pair("error", error)
            .append_pair("error_description", description);
        if let Some(state) = &query.state {
            redirect.query_pairs_mut().append_pair("state", state);
        }
        Redirect::temporary(redirect.as_str()).into_response()
    }

    pub async fn authorize(
        State(state): State<AppState>,
        Query(query): Query<AuthorizeQuery>,
        headers: HeaderMap,
    ) -> Response {
        let Some(service) = state.oidc.as_ref() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if query.response_type != "code"
            || query.client_id != service.client_id
            || !service
                .redirect_uris
                .iter()
                .any(|uri| uri == &query.redirect_uri)
            || query
                .code_challenge_method
                .as_deref()
                .is_some_and(|method| method != "S256")
            || query.code_challenge_method.is_some()
                && query.code_challenge.as_deref().is_none_or(str::is_empty)
        {
            return Self::callback_error(&query, "invalid_request", "OIDC 请求参数无效");
        }
        let Some(cookie) = cookie(&headers) else {
            return login_redirect(service, &query);
        };
        let Ok(Some((account, _))) = state.auth.web_session(cookie) else {
            return login_redirect(service, &query);
        };
        let code = random_token("qak_code_");
        service.codes.lock().await.insert(
            code.clone(),
            AuthorizationCode {
                user_id: account.id,
                email: account.email,
                client_id: query.client_id.clone(),
                redirect_uri: query.redirect_uri.clone(),
                code_challenge: query.code_challenge.clone(),
                scope: query.scope.clone(),
                nonce: query.nonce.clone(),
                expires_at: Utc::now().timestamp() + CODE_TTL_SECONDS,
            },
        );
        let mut redirect = Url::parse(&query.redirect_uri).expect("validated redirect URI");
        redirect.query_pairs_mut().append_pair("code", &code);
        if let Some(state) = query.state {
            redirect.query_pairs_mut().append_pair("state", &state);
        }
        Redirect::temporary(redirect.as_str()).into_response()
    }

    pub async fn token(
        State(state): State<AppState>,
        Form(request): Form<TokenRequest>,
    ) -> Response {
        let Some(service) = state.oidc.as_ref() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if request.grant_type != "authorization_code"
            || request.client_id != service.client_id
            || request.client_secret.as_deref() != Some(service.client_secret.as_str())
            || !service
                .redirect_uris
                .iter()
                .any(|uri| uri == &request.redirect_uri)
        {
            return Self::invalid("客户端认证失败");
        }
        let Some(code) = service.codes.lock().await.remove(&request.code) else {
            return Self::invalid("授权码无效或已使用");
        };
        if code.expires_at <= Utc::now().timestamp()
            || code.client_id != request.client_id
            || code.redirect_uri != request.redirect_uri
            || code.code_challenge.as_ref().is_some_and(|challenge| {
                request.code_verifier.as_deref().map(pkce_digest).as_deref()
                    != Some(challenge.as_str())
            })
        {
            return Self::invalid("授权码校验失败");
        }
        let now = Utc::now().timestamp();
        let expires = now + TOKEN_TTL_SECONDS;
        let access_token = random_token("qak_oidc_");
        service.tokens.lock().await.insert(
            access_token.clone(),
            OidcToken {
                user_id: code.user_id.clone(),
                email: code.email.clone(),
                expires_at: expires,
            },
        );
        let claims = Claims {
            iss: service.issuer.clone(),
            sub: code.user_id,
            aud: service.client_id.clone(),
            exp: expires,
            iat: now,
            email: code.email.clone(),
            email_verified: true,
            preferred_username: code.email.clone(),
            name: code.email.clone(),
            nonce: code.nonce,
        };
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(service.key_id.clone());
        let id_token = match encode(&header, &claims, service.signing_key.as_ref()) {
            Ok(token) => token,
            Err(_) => return Self::invalid("OIDC 签发令牌失败"),
        };
        Json(json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": TOKEN_TTL_SECONDS,
            "scope": code.scope,
            "id_token": id_token
        }))
        .into_response()
    }

    pub async fn userinfo(State(state): State<AppState>, headers: HeaderMap) -> Response {
        let Some(service) = state.oidc.as_ref() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Some(token) = bearer(&headers) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        let tokens = service.tokens.lock().await;
        let Some(user) = tokens
            .get(token)
            .filter(|value| value.expires_at > Utc::now().timestamp())
        else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        Json(json!({
            "sub": user.user_id,
            "email": user.email,
            "email_verified": true,
            "preferred_username": user.email,
            "name": user.email
        }))
        .into_response()
    }

    pub fn discovery(&self) -> Value {
        json!({
            "issuer": self.issuer,
            "authorization_endpoint": format!("{}/oauth/authorize", self.issuer),
            "token_endpoint": format!("{}/oauth/token", self.issuer),
            "userinfo_endpoint": format!("{}/oauth/userinfo", self.issuer),
            "jwks_uri": format!("{}/.well-known/jwks.json", self.issuer),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"],
            "scopes_supported": ["openid", "profile", "email"],
            "claims_supported": ["sub", "email", "email_verified", "preferred_username", "name"],
            "grant_types_supported": ["authorization_code"],
            "token_endpoint_auth_methods_supported": ["client_secret_post"],
            "code_challenge_methods_supported": ["S256"]
        })
    }

    pub fn jwks(&self) -> Value {
        self.jwks.clone()
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn login_redirect(service: &OidcService, query: &AuthorizeQuery) -> Response {
    let mut authorize =
        Url::parse(&format!("{}/oauth/authorize", service.issuer)).expect("valid issuer");
    authorize
        .query_pairs_mut()
        .append_pair("response_type", &query.response_type)
        .append_pair("client_id", &query.client_id)
        .append_pair("redirect_uri", &query.redirect_uri)
        .append_pair("scope", &query.scope)
        .append_pair(
            "code_challenge",
            query.code_challenge.as_deref().unwrap_or_default(),
        )
        .append_pair(
            "code_challenge_method",
            query.code_challenge_method.as_deref().unwrap_or("S256"),
        );
    if let Some(state) = &query.state {
        authorize.query_pairs_mut().append_pair("state", state);
    }
    if let Some(nonce) = &query.nonce {
        authorize.query_pairs_mut().append_pair("nonce", nonce);
    }
    let mut login = Url::parse(&format!("{}/", service.issuer)).expect("valid issuer");
    login
        .query_pairs_mut()
        .append_pair("oidc_return", authorize.as_str());
    Redirect::temporary(login.as_str()).into_response()
}

pub async fn discovery(State(state): State<AppState>) -> Response {
    state
        .oidc
        .as_ref()
        .map(|service| Json(service.discovery()).into_response())
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

pub async fn jwks(State(state): State<AppState>) -> Response {
    state
        .oidc
        .as_ref()
        .map(|service| Json(service.jwks()).into_response())
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}
