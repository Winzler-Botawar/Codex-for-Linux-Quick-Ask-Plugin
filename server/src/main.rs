use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header::HeaderValue, HeaderMap, StatusCode},
    response::{
        sse::{Event, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use futures_util::{stream, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    env,
    net::SocketAddr,
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{broadcast, RwLock},
    time,
};
use tokio_util::sync::CancellationToken;
use tower_http::{
    cors::{AllowOrigin, Any, CorsLayer},
    trace::TraceLayer,
};
use tracing::{error, info};
use uuid::Uuid;

mod auth;
mod new_api;
mod oidc;
mod payments;
mod web_session;
use auth::{AuthContext, AuthError, AuthStore, RegistrationResult};

const DEFAULT_TTL_SECONDS: i64 = 86_400;
const DEFAULT_HEARTBEAT_SECONDS: i64 = 60;
const MAX_IMAGES: usize = 8;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    requests: Arc<RwLock<HashMap<String, Arc<RequestEntry>>>>,
    provider: Arc<DeepSeekProvider>,
    catalog: Arc<ModelCatalog>,
    auth: AuthStore,
    payments: Arc<payments::PaymentGateway>,
    new_api: Option<Arc<new_api::NewApiClient>>,
    oidc: Option<Arc<oidc::OidcService>>,
    new_api_use_balance: bool,
    ttl: ChronoDuration,
    mock: bool,
}

struct RequestEntry {
    id: String,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    inner: tokio::sync::Mutex<RequestData>,
    events: broadcast::Sender<StoredEvent>,
    cancel: CancellationToken,
    owner_user_id: Option<String>,
}

struct RequestData {
    status: RequestStatus,
    content_status: ContentStatus,
    model: String,
    provider: String,
    upstream_model: String,
    max_output_tokens: u32,
    question: Option<String>,
    selected_text: Option<String>,
    context_text: Option<String>,
    images: Vec<ImageInput>,
    history: Vec<HistoryTurn>,
    answer: String,
    finished_at: Option<DateTime<Utc>>,
    error: Option<ErrorBody>,
    usage: Usage,
    input_token_price: u64,
    output_token_price: u64,
    price_multiplier: f64,
    reserved_amount: u64,
    next_event_id: u64,
    events_cache: Vec<StoredEvent>,
    cancel_requested: bool,
    close_requested: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RequestStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Timeout,
    ProviderRejected,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ContentStatus {
    Available,
    Deleting,
    Deleted,
    Expired,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
struct StoredEvent {
    id: u64,
    event: String,
    data: Value,
}

#[derive(Debug, Deserialize)]
struct QuickAskRequest {
    model: String,
    question: String,
    #[serde(default)]
    selected_text: Option<String>,
    #[serde(default)]
    context_text: Option<String>,
    #[serde(default)]
    images: Vec<ImageInput>,
    #[serde(default)]
    history: Vec<HistoryTurn>,
    #[serde(default = "default_max_output_tokens")]
    max_output_tokens: u32,
    #[serde(default, rename = "client_request_id")]
    _client_request_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AuthCredentials {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct ChallengeRequest {
    channel: String,
    address: String,
    purpose: String,
}

#[derive(Deserialize)]
struct RegisterRequest {
    email: String,
    password: String,
    challenge_id: Option<String>,
    code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

#[derive(Debug, Deserialize)]
struct ConfirmQuery {
    token: String,
}

#[derive(Debug, Deserialize)]
struct ApiKeyCreateRequest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

fn default_max_output_tokens() -> u32 {
    2048
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct ImageInput {
    mime_type: String,
    data: String,
    #[serde(default)]
    detail: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct HistoryTurn {
    question: String,
    answer: String,
}

#[derive(Debug, Serialize)]
struct QuickAskAccepted {
    request_id: String,
    status: RequestStatus,
    created_at: DateTime<Utc>,
    reconnect_until: DateTime<Utc>,
    reserved_amount: u64,
}

#[derive(Debug, Serialize)]
struct QuickAskStatus {
    request_id: String,
    status: RequestStatus,
    content_status: ContentStatus,
    created_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    error: Option<ErrorBody>,
    usage: Option<Usage>,
}

#[derive(Debug, Clone, Serialize)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_tokens: Option<u64>,
    billed_amount: u64,
    currency: String,
}

#[derive(Debug, Serialize)]
struct TransientLease {
    request_id: String,
    lease_until: DateTime<Utc>,
    absolute_expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Clone)]
struct ErrorBody {
    code: String,
    message: String,
    request_id: Option<String>,
    retryable: bool,
    action: String,
}

#[derive(Clone)]
struct DeepSeekProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
    model: String,
    new_api_base_url: Option<String>,
    new_api_api_key: Option<String>,
    new_api_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModelDefinition {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    provider: String,
    #[serde(skip_serializing)]
    upstream_model: String,
    enabled: bool,
    supports_images: bool,
    max_input_tokens: u32,
    max_output_tokens: u32,
    input_token_price: u64,
    output_token_price: u64,
    #[serde(default = "default_currency")]
    currency: String,
    #[serde(default = "default_multiplier")]
    multiplier: f64,
}

fn default_currency() -> String {
    "CNY".to_string()
}

fn default_multiplier() -> f64 {
    1.0
}

fn token_cost(tokens: u64, price_per_million: u64, multiplier: f64) -> u64 {
    if tokens == 0 || price_per_million == 0 || !multiplier.is_finite() || multiplier <= 0.0 {
        return 0;
    }
    let amount = tokens as f64 * price_per_million as f64 * multiplier / 1_000_000.0;
    if !amount.is_finite() || amount <= 0.0 {
        0
    } else if amount >= u64::MAX as f64 {
        u64::MAX
    } else {
        amount.ceil() as u64
    }
}

fn estimate_request_charge(model: &ModelDefinition, payload: &QuickAskRequest) -> u64 {
    let mut input_chars = payload.question.chars().count();
    input_chars += payload
        .selected_text
        .as_deref()
        .unwrap_or_default()
        .chars()
        .count();
    input_chars += payload
        .context_text
        .as_deref()
        .unwrap_or_default()
        .chars()
        .count();
    input_chars += payload
        .history
        .iter()
        .map(|turn| turn.question.chars().count() + turn.answer.chars().count())
        .sum::<usize>();
    let input_tokens = ((input_chars as u64).saturating_add(3) / 4).max(1);
    token_cost(input_tokens, model.input_token_price, model.multiplier).saturating_add(token_cost(
        payload.max_output_tokens as u64,
        model.output_token_price,
        model.multiplier,
    ))
}

fn usage_charge(data: &RequestData) -> u64 {
    token_cost(
        data.usage.input_tokens,
        data.input_token_price,
        data.price_multiplier,
    )
    .saturating_add(token_cost(
        data.usage.output_tokens,
        data.output_token_price,
        data.price_multiplier,
    ))
}

async fn settle_or_release_billing(state: &AppState, entry: &RequestEntry, charge: Option<u64>) {
    if entry.owner_user_id.is_none() || state.new_api_use_balance {
        return;
    }
    let result = match charge {
        Some(amount) => state.auth.settle_request(&entry.id, amount),
        None => state.auth.release_request(&entry.id),
    };
    if let Err(error) = result {
        error!(request_id = %entry.id, code = error.code, "failed to settle request billing");
    }
}

#[derive(Clone)]
struct ModelCatalog {
    models: Arc<HashMap<String, ModelDefinition>>,
    default_model: String,
    version: String,
}

impl ModelCatalog {
    fn from_env(default_model: &str) -> Self {
        let supports_images = env::var("DEEPSEEK_SUPPORTS_IMAGES")
            .map(|value| matches!(value.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(true);
        let default_definition = ModelDefinition {
            id: default_model.to_string(),
            name: env::var("DEEPSEEK_MODEL_NAME").unwrap_or_else(|_| "DeepSeek".to_string()),
            description: env::var("DEEPSEEK_MODEL_DESCRIPTION")
                .unwrap_or_else(|_| "DeepSeek 模型".to_string()),
            provider: "deepseek".to_string(),
            upstream_model: default_model.to_string(),
            enabled: true,
            supports_images,
            max_input_tokens: 64_000,
            max_output_tokens: 32_768,
            input_token_price: 0,
            output_token_price: 0,
            currency: env::var("MODEL_CURRENCY").unwrap_or_else(|_| default_currency()),
            multiplier: env::var("MODEL_MULTIPLIER")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value >= 0.0)
                .unwrap_or_else(default_multiplier),
        };
        let definitions = env::var("MODEL_CATALOG_JSON")
            .ok()
            .and_then(|value| serde_json::from_str::<Vec<ModelDefinition>>(&value).ok())
            .filter(|models| !models.is_empty())
            .unwrap_or_else(|| vec![default_definition]);
        let mut models = HashMap::new();
        for model in definitions {
            models.insert(model.id.clone(), model);
        }
        let default_model = if models.contains_key(default_model) {
            default_model.to_string()
        } else {
            models
                .values()
                .find(|model| model.enabled)
                .map(|model| model.id.clone())
                .unwrap_or_else(|| default_model.to_string())
        };
        let version = env::var("MODEL_CATALOG_VERSION").unwrap_or_else(|_| Utc::now().to_rfc3339());
        Self {
            models: Arc::new(models),
            default_model,
            version,
        }
    }

    fn resolve(&self, requested: &str) -> Option<ModelDefinition> {
        let id = if requested.trim().is_empty() {
            self.default_model.as_str()
        } else {
            requested.trim()
        };
        self.models.get(id).cloned()
    }

    fn public_models(&self) -> Vec<ModelDefinition> {
        let mut models = self.models.values().cloned().collect::<Vec<_>>();
        models.sort_by(|left, right| left.id.cmp(&right.id));
        models
    }
}

#[derive(Debug)]
struct ProviderError {
    code: &'static str,
    message: String,
    retryable: bool,
    action: &'static str,
}

impl ProviderError {
    fn new(
        code: &'static str,
        message: impl Into<String>,
        retryable: bool,
        action: &'static str,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            retryable,
            action,
        }
    }
}

impl IntoResponse for ProviderError {
    fn into_response(self) -> Response {
        api_error(
            StatusCode::BAD_GATEWAY,
            self.code,
            self.message,
            self.retryable,
            self.action,
            None,
        )
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            env::var("RUST_LOG").unwrap_or_else(|_| "quick_ask_server=info,tower_http=info".into()),
        )
        .init();

    let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);
    let ttl_seconds = env::var("CONTENT_TTL_SECONDS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_TTL_SECONDS);
    let mock = env::var("DEEPSEEK_MOCK")
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(true);
    let authentication_required = env::var("AUTH_REQUIRED")
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false);
    let auth_db_path = env::var("AUTH_DB_PATH").unwrap_or_else(|_| "quick-ask-auth.db".into());
    let email_confirmation_required = env::var("EMAIL_CONFIRM_REQUIRED")
        .map(|value| matches!(value.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false);
    let mailer = auth::EmailSender::from_env()
        .unwrap_or_else(|error| panic!("cannot configure SMTP email sender: {error}"));
    let auth = AuthStore::open(
        &auth_db_path,
        authentication_required,
        email_confirmation_required,
        mailer,
    )
    .unwrap_or_else(|error| panic!("cannot open auth database {auth_db_path}: {error}"));
    let payments = Arc::new(
        payments::PaymentGateway::from_env()
            .unwrap_or_else(|error| panic!("cannot configure payment gateway: {error}")),
    );
    let new_api = new_api::NewApiClient::from_env().map(Arc::new);
    let oidc = oidc::OidcService::from_env()
        .expect("OIDC configuration must be valid when enabled")
        .map(Arc::new);
    let new_api_use_balance = env::var("NEW_API_USE_BALANCE")
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false);
    let provider = DeepSeekProvider {
        client: Client::new(),
        base_url: env::var("DEEPSEEK_BASE_URL")
            .unwrap_or_else(|_| "https://api.deepseek.com".into()),
        api_key: env::var("DEEPSEEK_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty()),
        model: env::var("DEEPSEEK_MODEL").unwrap_or_else(|_| "deepseek-flash".into()),
        new_api_base_url: env::var("NEW_API_BASE_URL")
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty()),
        new_api_api_key: env::var("NEW_API_API_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty()),
        new_api_model: env::var("NEW_API_MODEL")
            .ok()
            .filter(|value| !value.trim().is_empty()),
    };
    let catalog = Arc::new(ModelCatalog::from_env(&provider.model));
    let cors = match env::var("CORS_ALLOW_ORIGIN")
        .ok()
        .filter(|origin| !origin.trim().is_empty())
    {
        Some(origin) => {
            let origins = origin
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| {
                    value
                        .parse::<HeaderValue>()
                        .expect("valid CORS_ALLOW_ORIGIN")
                })
                .collect::<Vec<_>>();
            let allow_origin = if origins.len() == 1 {
                AllowOrigin::exact(origins[0].clone())
            } else {
                AllowOrigin::list(origins)
            };
            CorsLayer::new()
                .allow_origin(allow_origin)
                .allow_methods(Any)
                .allow_headers(Any)
        }
        None => CorsLayer::permissive(),
    };

    let state = AppState {
        requests: Arc::new(RwLock::new(HashMap::new())),
        provider: Arc::new(provider),
        catalog,
        auth,
        payments,
        new_api,
        oidc,
        new_api_use_balance,
        ttl: ChronoDuration::seconds(ttl_seconds),
        mock,
    };
    spawn_cleanup(state.clone());

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/.well-known/openid-configuration", get(oidc::discovery))
        .route("/.well-known/jwks.json", get(oidc::jwks))
        .route("/oauth/authorize", get(oidc::OidcService::authorize))
        .route("/oauth/token", post(oidc::OidcService::token))
        .route("/oauth/userinfo", get(oidc::OidcService::userinfo))
        .route("/v1/auth/challenge", post(challenge_auth))
        .route("/v1/auth/register", post(register_auth))
        .route("/v1/auth/login", post(login_auth))
        .route("/v1/auth/session", get(web_session::restore))
        .route("/v1/auth/refresh", post(refresh_auth))
        .route("/v1/auth/confirm", get(confirm_auth))
        .route("/v1/auth/logout", post(logout_auth))
        .route("/v1/api-keys", get(list_api_keys).post(create_api_key))
        .route(
            "/v1/api-keys/{key_id}",
            axum::routing::delete(revoke_api_key),
        )
        .route("/v1/models", get(list_models))
        .route("/v1/catalog", get(public_catalog))
        .route("/v1/usage", get(auth::usage::report))
        .route("/v1/balance", get(auth::billing::get_balance))
        .route("/v1/billing/topups", post(create_topup).get(list_topups))
        .route("/v1/billing/topups/{topup_id}", get(get_topup))
        .route(
            "/v1/billing/topups/{topup_id}/checkout",
            get(topup_checkout),
        )
        .route("/v1/webhooks/payments/{provider}", post(payment_webhook))
        .route_layer(axum::middleware::from_fn(web_session::guard))
        .route("/v1/capabilities", get(capabilities))
        .route("/v1/quick-ask", post(create_quick_ask))
        .route(
            "/v1/quick-ask/{request_id}",
            get(get_quick_ask).delete(close_quick_ask),
        )
        .route("/v1/quick-ask/{request_id}/events", get(stream_events))
        .route("/v1/quick-ask/{request_id}/heartbeat", post(heartbeat))
        .route("/v1/quick-ask/{request_id}/cancel", post(cancel_quick_ask))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .layer(cors)
        .layer(axum::middleware::from_fn(web_session::relay_cors))
        .layer(
            TraceLayer::new_for_http().make_span_with(|req: &axum::extract::Request| {
                // Never include email confirmation tokens in request spans.
                tracing::debug_span!("request", method = %req.method(), path = req.uri().path())
            }),
        )
        .with_state(state);

    let address: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("valid HOST and PORT");
    info!(%address, "quick ask local server listening");
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("bind server port");
    axum::serve(listener, app).await.expect("server failed");
}

async fn healthz() -> Json<Value> {
    Json(json!({"ok": true, "service": "quick-ask-server"}))
}

async fn create_topup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<auth::billing::TopUpRequest>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后充值",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    let provider = payload.payment_provider.trim().to_lowercase();
    if !state.payments.configured(&provider) {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "payment_provider_not_configured",
            "该支付方式尚未配置商户凭据",
            false,
            "contact_support",
            None,
        );
    }
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let order = match state.auth.create_topup(
        &auth.user_id,
        payload.amount,
        &payload.currency,
        &provider,
        key,
        payload.return_url.as_deref(),
    ) {
        Ok(order) => order,
        Err(error) => return auth_failure(error),
    };
    if order.status == "pending" && order.checkout_url.is_none() {
        let checkout = match state
            .payments
            .create_checkout(
                &provider,
                &order.id,
                order.amount,
                payload.return_url.as_deref(),
            )
            .await
        {
            Ok(checkout) => checkout,
            Err(error) => {
                return api_error(
                    StatusCode::BAD_GATEWAY,
                    "payment_order_failed",
                    error,
                    true,
                    "retry",
                    None,
                )
            }
        };
        if let Err(error) = state
            .auth
            .attach_checkout(&order.id, &auth.user_id, &checkout)
        {
            return auth_failure(error);
        }
    }
    match state.auth.topup(&auth.user_id, &order.id) {
        Ok(order) => (StatusCode::CREATED, Json(order)).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn list_topups(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后查看充值订单",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    match state.auth.list_topups(&auth.user_id) {
        Ok(orders) => Json(json!({"orders": orders})).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn get_topup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(topup_id): Path<String>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后查看充值订单",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    match state.auth.topup(&auth.user_id, &topup_id) {
        Ok(order) => Json(order).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn topup_checkout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(topup_id): Path<String>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后支付",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    match state.auth.checkout_payload(&auth.user_id, &topup_id) {
        Ok(Some((provider, payload))) if provider == "alipay" => {
            let html = payload
                .get("html")
                .and_then(Value::as_str)
                .unwrap_or_default();
            ([
                ("cache-control", "no-store"),
                ("content-security-policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; form-action https://openapi.alipay.com https://openapi.alipaydev.com; base-uri 'none'"),
            ], Html(html.to_string())).into_response()
        }
        Ok(Some((_, payload))) => Json(payload).into_response(),
        Ok(None) => api_error(
            StatusCode::NOT_FOUND,
            "checkout_not_found",
            "支付页面不存在",
            false,
            "none",
            None,
        ),
        Err(error) => auth_failure(error),
    }
}

async fn payment_webhook(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    body: String,
) -> Response {
    let notification = match provider.as_str() {
        "wechat" => match state.payments.verify_wechat(&headers, &body) {
            Ok(notification) => notification,
            Err(error) => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_payment_callback",
                    error,
                    false,
                    "retry",
                    None,
                )
            }
        },
        "alipay" => match state.payments.verify_alipay(&body).await {
            Ok(notification) => notification,
            Err(error) => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_payment_callback",
                    error,
                    false,
                    "retry",
                    None,
                )
            }
        },
        _ => {
            return api_error(
                StatusCode::NOT_FOUND,
                "unsupported_payment_provider",
                "不支持的支付方式",
                false,
                "none",
                None,
            )
        }
    };
    match state.auth.credit_topup(
        &provider,
        &notification.event_id,
        &notification.order_id,
        notification.provider_order_id.as_deref(),
        notification.amount,
        &notification.currency,
    ) {
        Ok(settlement) => {
            info!(
                order_id = %settlement.order_id,
                already_processed = settlement.already_processed,
                provider = %provider,
                "payment callback credited top-up"
            );
            if provider == "alipay" {
                (StatusCode::OK, "success").into_response()
            } else {
                (
                    StatusCode::OK,
                    Json(json!({"code":"SUCCESS","message":"成功"})),
                )
                    .into_response()
            }
        }
        Err(error) => auth_failure(error),
    }
}

fn auth_failure(error: AuthError) -> Response {
    api_error(
        error.status,
        error.code,
        error.message,
        false,
        error.action,
        None,
    )
}

async fn challenge_auth(
    State(state): State<AppState>,
    Json(payload): Json<ChallengeRequest>,
) -> Response {
    if payload.channel != "email" || payload.purpose != "register" {
        return auth_failure(AuthError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_request",
            message: "仅支持邮箱注册验证码".into(),
            action: "none",
        });
    }
    match state.auth.request_code(&payload.address).await {
        Ok(challenge) => (StatusCode::ACCEPTED, Json(challenge)).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn ensure_new_api_binding(
    state: &AppState,
    tokens: &auth::AuthTokens,
    password: Option<&str>,
) -> Result<(), AuthError> {
    if !state.new_api_use_balance {
        return Ok(());
    }
    let Some(client) = state.new_api.as_ref() else {
        return Err(AuthError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "new_api_unavailable",
            message: "New API 账户服务尚未配置".into(),
            action: "retry",
        });
    };
    client
        .ensure_binding(
            &state.auth,
            &tokens.account.id,
            &tokens.account.email,
            password,
        )
        .await
        .map(|_| ())
}

async fn register_auth(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RegisterRequest>,
) -> Response {
    if payload.challenge_id.is_some() || payload.code.is_some() {
        let (Some(id), Some(code)) = (payload.challenge_id, payload.code) else {
            return auth_failure(AuthError {
                status: StatusCode::BAD_REQUEST,
                code: "invalid_request",
                message: "请获取并填写邮箱验证码".into(),
                action: "request_new_code",
            });
        };
        return match state
            .auth
            .register_verified(&payload.email, &payload.password, &id, &code)
        {
            Ok(tokens) => {
                match ensure_new_api_binding(&state, &tokens, Some(&payload.password)).await {
                    Ok(()) => web_session::signed_in(&headers, StatusCode::CREATED, tokens),
                    Err(error) => auth_failure(error),
                }
            }
            Err(error) => auth_failure(error),
        };
    }
    // Older desktop versions request a verification link instead of a code.
    let registration = match state.auth.register(&payload.email, &payload.password) {
        Ok(registration) => registration,
        Err(error) => return auth_failure(error),
    };
    match registration {
        RegistrationResult::Immediate(tokens) => {
            match ensure_new_api_binding(&state, &tokens, None).await {
                Ok(()) => web_session::signed_in(&headers, StatusCode::CREATED, tokens),
                Err(error) => auth_failure(error),
            }
        }
        RegistrationResult::Pending(pending) => {
            if let Err(error) = state
                .auth
                .send_confirmation(&pending.email, &pending.confirmation_token)
                .await
            {
                let _ = state.auth.remove_unverified(&pending.user_id);
                return auth_failure(error);
            }
            (StatusCode::ACCEPTED, Json(pending)).into_response()
        }
    }
}

fn confirmation_page(result: &Result<String, AuthError>) -> Html<String> {
    // Only static text goes into the template. Keep the email and token out of the page.
    let (title, message) = match result {
        Ok(_) => (
            "邮箱已确认",
            "你的 Quick Ask 账户已激活。现在可以使用注册时的邮箱和密码登录。",
        ),
        Err(e) if e.code == "confirmation_token_expired" => (
            "确认链接已过期",
            "确认链接的有效期为 24 小时。请联系 admin@quickask.app 获取帮助。",
        ),
        Err(e) if e.code == "invalid_confirmation_token" => (
            "链接无效或已使用",
            "如果你已确认邮箱，可以直接登录。否则，请打开确认邮件中的完整链接。",
        ),
        Err(_) => ("暂时无法确认邮箱", "请稍后重新打开邮件中的确认链接。"),
    };
    let (state, icon) = if result.is_ok() {
        ("success", "M76 62l5 5 9-10")
    } else {
        ("warning", "M83 55v8m0 5v.1")
    };
    Html(
        include_str!("confirmation.html")
            .replace("{{title}}", title)
            .replace("{{message}}", message)
            .replace("{{state}}", state)
            .replace("{{icon}}", icon),
    )
}

async fn confirm_auth(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Result<Query<ConfirmQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let result = match query {
        Ok(Query(q)) if !q.token.is_empty() => state.auth.confirm_email(&q.token),
        _ => Err(AuthError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_confirmation_token",
            message: "确认链接不完整".into(),
            action: "request_new_link",
        }),
    };
    confirmation_response(&headers, result)
}

fn confirmation_response(headers: &HeaderMap, result: Result<String, AuthError>) -> Response {
    let html = headers
        .get_all("accept")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|item| {
            let mut parts = item.split(';');
            parts
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("text/html")
                && !parts.any(|p| {
                    p.trim()
                        .strip_prefix("q=")
                        .and_then(|q| q.parse::<f32>().ok())
                        == Some(0.0)
                })
        });
    let response = if html {
        let status = result.as_ref().err().map_or(StatusCode::OK, |e| e.status);
        (status, confirmation_page(&result)).into_response()
    } else {
        match result {
            Ok(email) => Json(json!({
                "ok": true,
                "email": email,
                "message": "邮箱已确认，请返回 Quick Ask 登录"
            }))
            .into_response(),
            Err(error) => auth_failure(error),
        }
    };
    ([
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("vary", "Accept"),
        ("x-robots-tag", "noindex, nofollow"),
        ("content-security-policy", "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"),
    ], response).into_response()
}

async fn login_auth(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AuthCredentials>,
) -> Response {
    match state.auth.login(&payload.email, &payload.password) {
        Ok(tokens) => {
            match ensure_new_api_binding(&state, &tokens, Some(&payload.password)).await {
                Ok(()) => web_session::signed_in(&headers, StatusCode::OK, tokens),
                Err(error) => auth_failure(error),
            }
        }
        Err(error) => auth_failure(error),
    }
}

async fn refresh_auth(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> Response {
    match state.auth.refresh(&payload.refresh_token) {
        Ok(tokens) => (StatusCode::OK, Json(tokens)).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn logout_auth(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if web_session::requested(&headers) {
        return web_session::logout(&state.auth, &headers);
    }
    let auth = match state.auth.authenticate(&headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => return StatusCode::NO_CONTENT.into_response(),
        Err(error) => return auth_failure(error),
    };
    state.auth.logout(&auth);
    StatusCode::NO_CONTENT.into_response()
}

async fn create_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ApiKeyCreateRequest>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后申请密钥",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    if auth.session_id.is_none() {
        return api_error(
            StatusCode::UNAUTHORIZED,
            "session_required",
            "请使用账户登录令牌管理 API 密钥",
            false,
            "login",
            None,
        );
    }
    let created = if state.new_api_use_balance {
        let Some((_, token)) = state.auth.get_new_api_binding(&auth.user_id).ok().flatten() else {
            return auth_failure(AuthError {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "new_api_unavailable",
                message: "用户的 New API 账户尚未完成同步".into(),
                action: "retry",
            });
        };
        state.auth.create_api_key_with_secret(
            &auth,
            payload.name.as_deref().unwrap_or("Quick Ask Desktop"),
            &payload.scopes,
            payload.expires_at.as_deref(),
            &token,
        )
    } else {
        state.auth.create_api_key(
            &auth,
            payload.name.as_deref().unwrap_or("Quick Ask Desktop"),
            &payload.scopes,
            payload.expires_at.as_deref(),
        )
    };
    match created {
        Ok(created) => (
            StatusCode::CREATED,
            Json(json!({"key": created.summary, "secret": created.secret})),
        )
            .into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn list_api_keys(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后查看密钥",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    if auth.session_id.is_none() {
        return api_error(
            StatusCode::UNAUTHORIZED,
            "session_required",
            "请使用账户登录令牌管理 API 密钥",
            false,
            "login",
            None,
        );
    }
    match state.auth.list_api_keys(&auth) {
        Ok(keys) => (StatusCode::OK, Json(json!({"keys": keys}))).into_response(),
        Err(error) => auth_failure(error),
    }
}

async fn revoke_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(key_id): Path<String>,
) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return api_error(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "请先登录后撤销密钥",
                false,
                "login",
                None,
            )
        }
        Err(error) => return auth_failure(error),
    };
    if auth.session_id.is_none() {
        return api_error(
            StatusCode::UNAUTHORIZED,
            "session_required",
            "请使用账户登录令牌管理 API 密钥",
            false,
            "login",
            None,
        );
    }
    match state.auth.revoke_api_key(&auth, &key_id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => api_error(
            StatusCode::NOT_FOUND,
            "api_key_not_found",
            "密钥不存在或已撤销",
            false,
            "none",
            None,
        ),
        Err(error) => auth_failure(error),
    }
}

fn legacy_catalog_models(state: &AppState) -> Vec<Value> {
    state
        .catalog
        .public_models()
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| {
            json!({
                "id":m.id, "name":m.name, "supports_images":m.supports_images,
                "description":m.description,
                "max_input_tokens":m.max_input_tokens, "max_output_tokens":m.max_output_tokens
            })
        })
        .collect()
}

// The legacy paths remain available for desktop clients. New API is the
// source of truth whenever it is configured and healthy.
async fn public_catalog(State(state): State<AppState>) -> Response {
    let models = match state.new_api.as_ref() {
        Some(client) => match client.model_catalog().await {
            Ok(models) => models,
            Err(error) => {
                tracing::warn!(%error, "failed to read New API model catalog, using local fallback");
                legacy_catalog_models(&state)
            }
        },
        None => legacy_catalog_models(&state),
    };
    Json(json!({"models": models})).into_response()
}

async fn list_models(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match web_session::authenticate(&state.auth, &headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    if let Some(auth) = auth.as_ref() {
        if !auth.allows_scope("models:read") {
            return api_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "当前密钥没有读取模型列表的权限",
                false,
                "create_key",
                None,
            );
        }
    }
    let models = match state.new_api.as_ref() {
        Some(client) => match client.model_catalog().await {
            Ok(models) => models,
            Err(error) => {
                tracing::warn!(%error, "failed to read New API model catalog, using local fallback");
                legacy_catalog_models(&state)
            }
        },
        None => legacy_catalog_models(&state),
    };
    (
        StatusCode::OK,
        Json(json!({
            "catalog_version": Utc::now().to_rfc3339(),
            "models": models,
        })),
    )
        .into_response()
}

async fn capabilities(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "image_max_bytes": MAX_IMAGE_BYTES,
        "image_max_dimension": 8192,
        "request_max_bytes": MAX_REQUEST_BYTES,
        "max_images": MAX_IMAGES,
        "reconnect_window_seconds": state.ttl.num_seconds(),
        "content_max_age_seconds": state.ttl.num_seconds(),
        "heartbeat_interval_seconds": DEFAULT_HEARTBEAT_SECONDS,
        "image_formats": ["image/png", "image/jpeg", "image/webp"]
    }))
}

async fn create_quick_ask(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<QuickAskRequest>,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    if let Some(auth) = auth.as_ref() {
        if !auth.allows_scope("quick_ask") {
            return api_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "当前密钥没有调用模型的权限",
                false,
                "create_key",
                None,
            );
        }
    }
    if payload.question.trim().is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "question 不能为空",
            false,
            "none",
            None,
        );
    }
    let Some(model) = state.catalog.resolve(&payload.model) else {
        return api_error(
            StatusCode::NOT_FOUND,
            "model_not_found",
            "所选模型不存在，请刷新模型列表",
            false,
            "choose_model",
            None,
        );
    };
    if !model.enabled {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "model_unavailable",
            "所选模型当前不可用，请选择其他模型",
            true,
            "choose_model",
            None,
        );
    }
    if !payload.images.is_empty() && !model.supports_images {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "model_image_unsupported",
            "所选模型不支持图片输入，请选择支持图片的模型",
            false,
            "choose_model",
            None,
        );
    }
    if payload.max_output_tokens > model.max_output_tokens {
        return api_error(
            StatusCode::BAD_REQUEST,
            "max_output_tokens_exceeded",
            format!("所选模型最多支持 {} 个输出 token", model.max_output_tokens),
            false,
            "choose_model",
            None,
        );
    }
    if payload.images.len() > MAX_IMAGES {
        return api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            "图片数量超过限制",
            false,
            "none",
            None,
        );
    }
    for image in &payload.images {
        if !matches!(
            image.mime_type.as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        ) {
            return api_error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "image_format_unsupported",
                "图片格式不受支持",
                false,
                "none",
                None,
            );
        }
        let encoded_size = image.data.len();
        if encoded_size > (MAX_IMAGE_BYTES * 4 / 3 + 1024) {
            return api_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "image_too_large",
                "单张图片超过 20 MiB",
                false,
                "retry",
                None,
            );
        }
    }
    let request_id = format!("req_{}", Uuid::new_v4().simple());
    let reserved_amount = if state.new_api_use_balance {
        0
    } else {
        estimate_request_charge(&model, &payload)
    };
    if auth.is_some() && !state.new_api_use_balance {
        if let Err(error) = state.auth.reserve_request(
            auth.as_ref().expect("checked above").user_id.as_str(),
            &request_id,
            reserved_amount,
            &model.currency,
        ) {
            return auth_failure(error);
        }
    }
    let now = Utc::now();
    let expires_at = now + state.ttl;
    let (events, _) = broadcast::channel(128);
    let entry = Arc::new(RequestEntry {
        id: request_id.clone(),
        created_at: now,
        expires_at,
        inner: tokio::sync::Mutex::new(RequestData {
            status: RequestStatus::Queued,
            content_status: ContentStatus::Available,
            model: model.id.clone(),
            provider: model.provider.clone(),
            upstream_model: model.upstream_model.clone(),
            max_output_tokens: payload.max_output_tokens,
            question: Some(payload.question),
            selected_text: payload.selected_text,
            context_text: payload.context_text,
            images: payload.images,
            history: payload.history,
            answer: String::new(),
            finished_at: None,
            error: None,
            usage: Usage {
                input_tokens: 0,
                output_tokens: 0,
                image_tokens: None,
                billed_amount: 0,
                currency: model.currency.clone(),
            },
            input_token_price: model.input_token_price,
            output_token_price: model.output_token_price,
            price_multiplier: model.multiplier,
            reserved_amount,
            next_event_id: 0,
            events_cache: Vec::new(),
            cancel_requested: false,
            close_requested: false,
        }),
        events,
        cancel: CancellationToken::new(),
        owner_user_id: auth.as_ref().map(|value| value.user_id.clone()),
    });
    state
        .requests
        .write()
        .await
        .insert(request_id.clone(), entry.clone());

    let accepted = QuickAskAccepted {
        request_id: request_id.clone(),
        status: RequestStatus::Queued,
        created_at: now,
        reconnect_until: expires_at,
        reserved_amount,
    };
    let request_id_for_task = request_id.clone();
    tokio::spawn(async move {
        let store = state.auth.clone();
        if run_generation(state, entry.clone()).await.is_err() {
            error!(request_id = %request_id_for_task, "generation failed");
        }
        // The client may have purged the transient entry already. Use the resolved
        // public model ID, never the original request or the upstream model name.
        if let Some(owner) = &entry.owner_user_id {
            let (status, finish, usage) = {
                let data = entry.inner.lock().await;
                (
                    data.status,
                    data.finished_at.unwrap_or_else(Utc::now),
                    data.usage.clone(),
                )
            };
            if store
                .record_usage(
                    owner,
                    &entry.id,
                    &model.id,
                    entry.created_at,
                    finish,
                    status,
                    &usage,
                )
                .is_err()
            {
                error!(request_id = %entry.id, "failed to save usage metadata");
            }
        }
    });
    (StatusCode::ACCEPTED, Json(accepted)).into_response()
}

async fn get_quick_ask(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    let Some(entry) = find_owned_request(&state, &request_id, auth.as_ref()).await else {
        return api_error(
            StatusCode::NOT_FOUND,
            "request_not_found",
            "请求不存在",
            false,
            "none",
            Some(request_id),
        );
    };
    let data = entry.inner.lock().await;
    status_response(&entry, &data)
}

async fn heartbeat(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    let Some(entry) = find_owned_request(&state, &request_id, auth.as_ref()).await else {
        return api_error(
            StatusCode::NOT_FOUND,
            "request_not_found",
            "请求不存在",
            false,
            "none",
            Some(request_id),
        );
    };
    if Utc::now() >= entry.expires_at {
        settle_or_release_billing(&state, &entry, None).await;
        purge_entry(&entry, ContentStatus::Expired).await;
        return api_error(
            StatusCode::GONE,
            "reconnect_window_expired",
            "临时内容已过期",
            false,
            "none",
            Some(request_id),
        );
    }
    let data = entry.inner.lock().await;
    if data.content_status != ContentStatus::Available {
        return api_error(
            StatusCode::GONE,
            "request_content_deleted",
            "请求正文已经销毁",
            false,
            "none",
            Some(request_id),
        );
    }
    let lease_until = std::cmp::min(
        Utc::now() + ChronoDuration::seconds(DEFAULT_HEARTBEAT_SECONDS * 2),
        entry.expires_at,
    );
    (
        StatusCode::OK,
        Json(TransientLease {
            request_id: entry.id.clone(),
            lease_until,
            absolute_expires_at: entry.expires_at,
        }),
    )
        .into_response()
}

async fn cancel_quick_ask(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    let Some(entry) = find_owned_request(&state, &request_id, auth.as_ref()).await else {
        return api_error(
            StatusCode::NOT_FOUND,
            "request_not_found",
            "请求不存在",
            false,
            "none",
            Some(request_id),
        );
    };
    let mut data = entry.inner.lock().await;
    if matches!(data.status, RequestStatus::Queued | RequestStatus::Running) {
        entry.cancel.cancel();
        data.cancel_requested = true;
        data.status = RequestStatus::Cancelled;
        data.finished_at = Some(Utc::now());
        let _ = emit_locked(
            &entry,
            &mut data,
            "cancelled",
            json!({"request_id": entry.id, "status": "cancelled"}),
        );
    }
    status_response(&entry, &data)
}

async fn close_quick_ask(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    let Some(entry) = find_owned_request(&state, &request_id, auth.as_ref()).await else {
        // DELETE is idempotent after the transient record has been removed.
        return StatusCode::NO_CONTENT.into_response();
    };
    {
        let mut data = entry.inner.lock().await;
        data.close_requested = true;
        data.cancel_requested = true;
        entry.cancel.cancel();
        if matches!(data.status, RequestStatus::Queued | RequestStatus::Running) {
            data.status = RequestStatus::Cancelled;
            data.finished_at = Some(Utc::now());
            let _ = emit_locked(
                &entry,
                &mut data,
                "cancelled",
                json!({"request_id": entry.id, "status": "cancelled"}),
            );
        }
        data.content_status = ContentStatus::Deleting;
    }
    purge_entry(&entry, ContentStatus::Deleted).await;
    settle_or_release_billing(&state, &entry, None).await;
    let data = entry.inner.lock().await;
    (StatusCode::OK, Json(status_value(&entry, &data))).into_response()
}

async fn stream_events(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match state.auth.authenticate(&headers) {
        Ok(auth) => auth,
        Err(error) => return auth_failure(error),
    };
    let Some(entry) = find_owned_request(&state, &request_id, auth.as_ref()).await else {
        return api_error(
            StatusCode::NOT_FOUND,
            "request_not_found",
            "请求不存在",
            false,
            "none",
            Some(request_id),
        );
    };
    if Utc::now() >= entry.expires_at {
        purge_entry(&entry, ContentStatus::Expired).await;
        return api_error(
            StatusCode::GONE,
            "reconnect_window_expired",
            "临时内容已过期",
            false,
            "none",
            Some(request_id),
        );
    }
    let last_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let (initial, receiver) = {
        let data = entry.inner.lock().await;
        if data.content_status != ContentStatus::Available {
            return api_error(
                StatusCode::GONE,
                "request_content_deleted",
                "请求正文已经销毁",
                false,
                "none",
                Some(request_id),
            );
        }
        (
            data.events_cache
                .iter()
                .filter(|event| event.id > last_id)
                .cloned()
                .collect::<Vec<_>>(),
            entry.events.subscribe(),
        )
    };
    let events = stream::unfold(
        (VecDeque::from(initial), receiver, false),
        |(mut pending, mut receiver, closed)| async move {
            if closed {
                return None;
            }
            let event = if let Some(event) = pending.pop_front() {
                event
            } else {
                loop {
                    match receiver.recv().await {
                        Ok(event) => break event,
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            };
            let terminal = matches!(
                event.event.as_str(),
                "completed" | "failed" | "cancelled" | "expired"
            );
            let sse_event = Event::default()
                .id(event.id.to_string())
                .event(event.event)
                .json_data(event.data)
                .unwrap_or_else(|_| Event::default());
            Some((
                Ok::<Event, Infallible>(sse_event),
                (pending, receiver, terminal),
            ))
        },
    );
    Sse::new(events).into_response()
}

async fn run_generation(state: AppState, entry: Arc<RequestEntry>) -> Result<(), ProviderError> {
    let started = {
        let mut data = entry.inner.lock().await;
        if data.close_requested
            || data.cancel_requested
            || data.content_status != ContentStatus::Available
        {
            false
        } else {
            data.status = RequestStatus::Running;
            let _ = emit_locked(
                &entry,
                &mut data,
                "running",
                json!({"request_id": entry.id, "status": "running"}),
            );
            true
        }
    };
    if !started {
        settle_or_release_billing(&state, &entry, None).await;
        return Ok(());
    }
    let snapshot = {
        let data = entry.inner.lock().await;
        ProviderRequest {
            provider: data.provider.clone(),
            model: data.upstream_model.clone(),
            question: data.question.clone().unwrap_or_default(),
            selected_text: data.selected_text.clone(),
            context_text: data.context_text.clone(),
            images: data.images.clone(),
            history: data.history.clone(),
            max_output_tokens: data.max_output_tokens,
        }
    };
    let user_api_key = if state.new_api_use_balance {
        entry
            .owner_user_id
            .as_deref()
            .and_then(|user_id| state.auth.get_new_api_binding(user_id).ok().flatten())
            .map(|(_, token)| token)
    } else {
        None
    };
    let user_new_api_configured =
        user_api_key.is_some() && state.provider.new_api_base_url.is_some();
    let result = if snapshot.provider != "deepseek" {
        Err(ProviderError::new(
            "provider_unavailable",
            "该模型供应商尚未启用",
            true,
            "choose_model",
        ))
    } else if state.new_api_use_balance && user_api_key.is_none() {
        Err(ProviderError::new(
            "new_api_unavailable",
            "用户的 New API 账户尚未完成同步",
            true,
            "retry",
        ))
    } else if state.mock || (!state.provider.is_configured() && !user_new_api_configured) {
        if !state.mock && !state.provider.is_configured() && !user_new_api_configured {
            Err(ProviderError::new(
                "provider_auth_failed",
                "DeepSeek API 密钥未配置",
                false,
                "configure",
            ))
        } else {
            mock_stream(entry.clone()).await
        }
    } else {
        state
            .provider
            .stream_chat(snapshot, entry.clone(), user_api_key.as_deref())
            .await
    };
    if let Err(error) = result {
        {
            let mut data = entry.inner.lock().await;
            if data.content_status == ContentStatus::Available && !data.close_requested {
                data.status = RequestStatus::Failed;
                data.finished_at = Some(Utc::now());
                data.error = Some(ErrorBody {
                    code: error.code.into(),
                    message: error.message.clone(),
                    request_id: Some(entry.id.clone()),
                    retryable: error.retryable,
                    action: error.action.into(),
                });
                let error_body = data.error.clone();
                let _ = emit_locked(
                    &entry,
                    &mut data,
                    "failed",
                    json!({"request_id": entry.id, "status": "failed", "error": error_body}),
                );
            }
        }
        settle_or_release_billing(&state, &entry, None).await;
        return Ok(());
    }
    let charge = {
        let mut data = entry.inner.lock().await;
        if data.content_status == ContentStatus::Available
            && !data.close_requested
            && data.status != RequestStatus::Cancelled
        {
            data.status = RequestStatus::Completed;
            data.finished_at = Some(Utc::now());
            let charge = usage_charge(&data).min(data.reserved_amount);
            data.usage.billed_amount = charge;
            let usage = data.usage.clone();
            let _ = emit_locked(
                &entry,
                &mut data,
                "completed",
                json!({"request_id": entry.id, "status": "completed", "usage": usage}),
            );
            Some(charge)
        } else {
            None
        }
    };
    settle_or_release_billing(&state, &entry, charge).await;
    Ok(())
}

#[derive(Clone)]
struct ProviderRequest {
    provider: String,
    model: String,
    question: String,
    selected_text: Option<String>,
    context_text: Option<String>,
    images: Vec<ImageInput>,
    history: Vec<HistoryTurn>,
    max_output_tokens: u32,
}

impl DeepSeekProvider {
    fn is_configured(&self) -> bool {
        self.new_api_base_url.is_some() && self.new_api_api_key.is_some() || self.api_key.is_some()
    }

    async fn stream_chat(
        &self,
        request: ProviderRequest,
        entry: Arc<RequestEntry>,
        user_api_key: Option<&str>,
    ) -> Result<(), ProviderError> {
        let messages = build_messages(&request);
        let use_new_api = user_api_key.is_some() && self.new_api_base_url.is_some()
            || self.new_api_base_url.is_some() && self.new_api_api_key.is_some();
        let base_url = if use_new_api {
            self.new_api_base_url.as_deref().unwrap_or(&self.base_url)
        } else {
            self.base_url.as_str()
        };
        let model = if use_new_api {
            self.new_api_model
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(request.model.as_str())
        } else {
            request.model.as_str()
        };
        let body = json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "max_tokens": request.max_output_tokens,
            "stream_options": {"include_usage": true},
        });
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let api_key = if let Some(user_api_key) = user_api_key {
            Some(user_api_key)
        } else if use_new_api {
            self.new_api_api_key.as_deref()
        } else {
            self.api_key.as_deref()
        }
        .ok_or_else(|| {
            ProviderError::new(
                "provider_auth_failed",
                "DeepSeek API 密钥未配置",
                false,
                "configure",
            )
        })?;
        let response = tokio::select! {
            _ = entry.cancel.cancelled() => return Ok(()),
            result = self.client.post(url).bearer_auth(api_key).json(&body).send() => {
                result.map_err(|e| {
                    if e.is_timeout() {
                        ProviderError::new("provider_timeout", "DeepSeek 请求超时", true, "retry")
                    } else {
                        ProviderError::new(
                            "provider_unavailable",
                            "无法连接 DeepSeek 服务",
                            true,
                            "retry",
                        )
                    }
                })?
            }
        };
        let status = response.status();
        if !status.is_success() {
            let _ = response.text().await;
            let error = match status.as_u16() {
                401 | 403 => ProviderError::new(
                    "provider_auth_failed",
                    "DeepSeek API 密钥无效或无权限",
                    false,
                    "configure",
                ),
                404 => ProviderError::new(
                    "model_unavailable",
                    "DeepSeek 模型不可用",
                    false,
                    "choose_model",
                ),
                408 => ProviderError::new("provider_timeout", "DeepSeek 请求超时", true, "retry"),
                429 => ProviderError::new(
                    "provider_rate_limited",
                    "DeepSeek 请求过于频繁",
                    true,
                    "retry",
                ),
                400..=499 => ProviderError::new(
                    "provider_rejected",
                    "DeepSeek 拒绝了请求，请检查模型和输入",
                    false,
                    "check_request",
                ),
                _ => ProviderError::new(
                    "provider_unavailable",
                    "DeepSeek 服务暂时不可用",
                    true,
                    "retry",
                ),
            };
            return Err(error);
        }
        let mut body_stream = response.bytes_stream();
        let mut buffer = String::new();
        loop {
            let next_chunk = tokio::select! {
                _ = entry.cancel.cancelled() => return Ok(()),
                chunk = body_stream.next() => chunk,
            };
            let Some(chunk) = next_chunk else {
                break;
            };
            let chunk = chunk.map_err(|_| {
                ProviderError::new(
                    "provider_stream_error",
                    "DeepSeek 流式连接中断",
                    true,
                    "retry",
                )
            })?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buffer.find('\n') {
                let mut line = buffer.drain(..=pos).collect::<String>();
                line = line.trim().to_string();
                if let Some(payload) = line.strip_prefix("data:") {
                    let payload = payload.trim();
                    if payload == "[DONE]" {
                        return Ok(());
                    }
                    if let Ok(value) = serde_json::from_str::<Value>(payload) {
                        update_usage(&entry, &value).await;
                        if let Some(text) = value
                            .pointer("/choices/0/delta/content")
                            .and_then(Value::as_str)
                        {
                            append_delta(&entry, text).await;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn build_messages(request: &ProviderRequest) -> Vec<Value> {
    let mut messages = Vec::new();
    for turn in &request.history {
        messages.push(json!({"role": "user", "content": turn.question}));
        messages.push(json!({"role": "assistant", "content": turn.answer}));
    }
    let mut text = request.question.clone();
    if let Some(selected) = &request.selected_text {
        if !selected.is_empty() {
            text.push_str("\n\n选中内容:\n");
            text.push_str(selected);
        }
    }
    if let Some(context) = &request.context_text {
        if !context.is_empty() {
            text.push_str("\n\n上下文:\n");
            text.push_str(context);
        }
    }
    if request.images.is_empty() {
        messages.push(json!({"role": "user", "content": text}));
    } else {
        let mut parts = vec![json!({"type": "text", "text": text})];
        for image in &request.images {
            let data_url = if image.data.starts_with("data:") {
                image.data.clone()
            } else {
                format!("data:{};base64,{}", image.mime_type, image.data)
            };
            let mut image_url = json!({"url": data_url});
            if let Some(detail) = &image.detail {
                image_url["detail"] = Value::String(detail.clone());
            }
            parts.push(json!({"type": "image_url", "image_url": image_url}));
        }
        messages.push(json!({"role": "user", "content": parts}));
    }
    messages
}

async fn append_delta(entry: &Arc<RequestEntry>, text: &str) {
    let mut data = entry.inner.lock().await;
    if data.cancel_requested
        || data.close_requested
        || data.content_status != ContentStatus::Available
    {
        return;
    }
    data.answer.push_str(text);
    let _ = emit_locked(
        &entry,
        &mut data,
        "delta",
        json!({"request_id": entry.id, "text": text}),
    );
}

#[derive(Debug, Default, PartialEq, Eq)]
struct UsageDelta {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    image_tokens: Option<u64>,
}

fn parse_usage(value: &Value) -> Option<UsageDelta> {
    let usage = value.get("usage")?.as_object()?;
    let input_tokens = usage
        .get("prompt_tokens")
        .or_else(|| usage.get("input_tokens"))
        .and_then(Value::as_u64);
    let output_tokens = usage
        .get("completion_tokens")
        .or_else(|| usage.get("output_tokens"))
        .and_then(Value::as_u64);
    let image_tokens = usage
        .get("image_tokens")
        .or_else(|| usage.get("input_image_tokens"))
        .and_then(Value::as_u64)
        .or_else(|| {
            usage
                .get("prompt_tokens_details")
                .and_then(Value::as_object)
                .and_then(|details| details.get("image_tokens"))
                .and_then(Value::as_u64)
        });
    if input_tokens.is_none() && output_tokens.is_none() && image_tokens.is_none() {
        return None;
    }
    Some(UsageDelta {
        input_tokens,
        output_tokens,
        image_tokens,
    })
}

async fn update_usage(entry: &Arc<RequestEntry>, value: &Value) {
    let Some(delta) = parse_usage(value) else {
        return;
    };
    let mut data = entry.inner.lock().await;
    if let Some(input_tokens) = delta.input_tokens {
        data.usage.input_tokens = input_tokens;
    }
    if let Some(output_tokens) = delta.output_tokens {
        data.usage.output_tokens = output_tokens;
    }
    if delta.image_tokens.is_some() {
        data.usage.image_tokens = delta.image_tokens;
    }
}

async fn mock_stream(entry: Arc<RequestEntry>) -> Result<(), ProviderError> {
    let question = {
        let data = entry.inner.lock().await;
        data.question.clone().unwrap_or_default()
    };
    let text = format!("本地模拟 DeepSeek 回答：已收到你的问题“{}”。", question);
    for part in text.chars().collect::<Vec<_>>().chunks(8) {
        {
            let data = entry.inner.lock().await;
            if data.cancel_requested
                || data.close_requested
                || data.content_status != ContentStatus::Available
            {
                return Ok(());
            }
        }
        append_delta(&entry, &part.iter().collect::<String>()).await;
        time::sleep(Duration::from_millis(30)).await;
    }
    Ok(())
}

fn emit_locked(
    entry: &Arc<RequestEntry>,
    data: &mut RequestData,
    event: &str,
    payload: Value,
) -> u64 {
    data.next_event_id += 1;
    let stored = StoredEvent {
        id: data.next_event_id,
        event: event.to_string(),
        data: payload,
    };
    data.events_cache.push(stored.clone());
    if data.events_cache.len() > 256 {
        let excess = data.events_cache.len() - 256;
        data.events_cache.drain(..excess);
    }
    let _ = entry.events.send(stored.clone());
    stored.id
}

async fn purge_entry(entry: &Arc<RequestEntry>, content_status: ContentStatus) {
    entry.cancel.cancel();
    let mut data = entry.inner.lock().await;
    data.model.clear();
    data.provider.clear();
    data.upstream_model.clear();
    data.max_output_tokens = 0;
    data.question = None;
    data.selected_text = None;
    data.context_text = None;
    data.images.clear();
    data.history.clear();
    data.answer.clear();
    data.content_status = content_status;
    data.events_cache.clear();
}

fn spawn_cleanup(state: AppState) {
    tokio::spawn(async move {
        let interval_seconds = (state.ttl.num_seconds() / 10).clamp(1, 60);
        let mut next_usage_cleanup = Utc::now();
        let mut ticker = time::interval(Duration::from_secs(interval_seconds as u64));
        loop {
            ticker.tick().await;
            if Utc::now() >= next_usage_cleanup {
                if state.auth.purge_usage().is_err() {
                    error!("failed to expire usage metadata");
                }
                next_usage_cleanup = Utc::now() + ChronoDuration::hours(1);
            }
            let entries: Vec<_> = state.requests.read().await.values().cloned().collect();
            for entry in entries {
                if Utc::now() >= entry.expires_at {
                    let mut data = entry.inner.lock().await;
                    if data.content_status == ContentStatus::Available {
                        data.cancel_requested = true;
                        data.status = RequestStatus::Timeout;
                        data.finished_at = Some(Utc::now());
                        let _ = emit_locked(
                            &entry,
                            &mut data,
                            "expired",
                            json!({"request_id": entry.id, "status": "timeout"}),
                        );
                        drop(data);
                        settle_or_release_billing(&state, &entry, None).await;
                        purge_entry(&entry, ContentStatus::Expired).await;
                    }
                }
            }
        }
    });
}

async fn find_request(state: &AppState, request_id: &str) -> Option<Arc<RequestEntry>> {
    state.requests.read().await.get(request_id).cloned()
}

async fn find_owned_request(
    state: &AppState,
    request_id: &str,
    auth: Option<&AuthContext>,
) -> Option<Arc<RequestEntry>> {
    let entry = find_request(state, request_id).await?;
    match (&entry.owner_user_id, auth) {
        (Some(owner), Some(auth)) if owner == &auth.user_id => Some(entry),
        (None, None) if !state.auth.required => Some(entry),
        _ => None,
    }
}

fn status_response(entry: &RequestEntry, data: &RequestData) -> Response {
    (StatusCode::OK, Json(status_value(entry, data))).into_response()
}

fn status_value(entry: &RequestEntry, data: &RequestData) -> QuickAskStatus {
    QuickAskStatus {
        request_id: entry.id.clone(),
        status: data.status,
        content_status: data.content_status,
        created_at: entry.created_at,
        finished_at: data.finished_at,
        error: data.error.clone(),
        usage: Some(data.usage.clone()),
    }
}

fn api_error(
    status: StatusCode,
    code: &str,
    message: impl Into<String>,
    retryable: bool,
    action: &str,
    request_id: Option<String>,
) -> Response {
    let body = json!({"error": ErrorBody {
        code: code.to_string(),
        message: message.into(),
        request_id,
        retryable,
        action: action.to_string(),
    }});
    (status, Json(body)).into_response()
}

#[cfg(test)]
fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn confirmation_links_render_once_without_leaking_account_data() {
        let auth = AuthStore::open(":memory:", true, true, None).unwrap();
        let email = "user@example.com";
        let RegistrationResult::Pending(pending) = auth.register(email, "Example123!").unwrap()
        else {
            panic!("expected pending registration");
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            "accept",
            HeaderValue::from_static("text/html,application/xhtml+xml,*/*;q=0.8"),
        );
        for (expected, title) in [
            (StatusCode::OK, "邮箱已确认"),
            (StatusCode::BAD_REQUEST, "链接无效或已使用"),
        ] {
            let response =
                confirmation_response(&headers, auth.confirm_email(&pending.confirmation_token));
            assert_eq!(response.status(), expected);
            assert_eq!(response.headers()["referrer-policy"], "no-referrer");
            assert_eq!(response.headers()["cache-control"], "no-store");
            let bytes = axum::body::to_bytes(response.into_body(), 16384)
                .await
                .unwrap();
            let html = std::str::from_utf8(&bytes).unwrap();
            assert!(html.contains(title));
            assert!(html.contains("https://quickask.app/#register"));
            assert!(html.contains("https://quickask.app/#login"));
            assert!(!html.contains(email) && !html.contains(&pending.confirmation_token));
        }
    }

    #[test]
    fn confirmation_keeps_json_for_api_clients() {
        for accept in ["application/json", "*/*", "text/html;q=0,application/json"] {
            let mut headers = HeaderMap::new();
            headers.insert("accept", HeaderValue::from_static(accept));
            let response = confirmation_response(&headers, Ok("user@example.com".into()));
            assert_eq!(response.headers()["content-type"], "application/json");
        }
    }

    #[test]
    fn builds_text_and_image_context_for_deepseek() {
        let request = ProviderRequest {
            provider: "deepseek".into(),
            model: "deepseek-flash".into(),
            question: "问题".into(),
            selected_text: Some("选中文本".into()),
            context_text: Some("页面上下文".into()),
            images: vec![ImageInput {
                mime_type: "image/png".into(),
                data: "aGVsbG8=".into(),
                detail: Some("auto".into()),
            }],
            history: vec![HistoryTurn {
                question: "上一问".into(),
                answer: "上一答".into(),
            }],
            max_output_tokens: 100,
        };
        let messages = build_messages(&request);
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0]["role"], "user");
        let parts = messages[2]["content"].as_array().unwrap();
        assert!(parts[0]["text"].as_str().unwrap().contains("选中文本"));
        assert_eq!(parts[1]["type"], "image_url");
        assert!(parts[1]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
    }

    #[test]
    fn truncates_provider_errors() {
        assert_eq!(truncate("abcdef", 3), "abc");
    }

    #[test]
    fn parses_stream_usage_from_openai_compatible_provider() {
        let value = json!({
            "usage": {
                "prompt_tokens": 12,
                "completion_tokens": 7,
                "prompt_tokens_details": {"image_tokens": 3}
            }
        });
        assert_eq!(
            parse_usage(&value),
            Some(UsageDelta {
                input_tokens: Some(12),
                output_tokens: Some(7),
                image_tokens: Some(3),
            })
        );
    }

    #[test]
    fn ignores_provider_chunks_without_usage() {
        assert_eq!(parse_usage(&json!({"choices": []})), None);
    }

    #[test]
    fn model_metadata_keeps_legacy_catalogs_compatible() {
        let model: ModelDefinition = serde_json::from_value(json!({
            "id": "deepseek-flash",
            "name": "DeepSeek",
            "provider": "deepseek",
            "upstream_model": "deepseek-flash",
            "enabled": true,
            "supports_images": true,
            "max_input_tokens": 64000,
            "max_output_tokens": 32768,
            "input_token_price": 0,
            "output_token_price": 0
        }))
        .unwrap();
        assert_eq!(model.currency, "CNY");
        assert_eq!(model.multiplier, 1.0);
        assert!(model.description.is_empty());
    }
}
