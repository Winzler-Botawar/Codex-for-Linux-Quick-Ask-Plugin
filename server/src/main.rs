use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{header::HeaderValue, HeaderMap, StatusCode},
    response::{
        sse::{Event, Sse},
        IntoResponse, Response,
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
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing::{error, info};
use uuid::Uuid;

const DEFAULT_TTL_SECONDS: i64 = 86_400;
const DEFAULT_HEARTBEAT_SECONDS: i64 = 60;
const MAX_IMAGES: usize = 8;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    requests: Arc<RwLock<HashMap<String, Arc<RequestEntry>>>>,
    provider: Arc<DeepSeekProvider>,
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
}

struct RequestData {
    status: RequestStatus,
    content_status: ContentStatus,
    model: String,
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
    currency: &'static str,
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
    let provider = DeepSeekProvider {
        client: Client::new(),
        base_url: env::var("DEEPSEEK_BASE_URL")
            .unwrap_or_else(|_| "https://api.deepseek.com".into()),
        api_key: env::var("DEEPSEEK_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty()),
        model: env::var("DEEPSEEK_MODEL").unwrap_or_else(|_| "deepseek-flash".into()),
    };
    let cors = match env::var("CORS_ALLOW_ORIGIN")
        .ok()
        .filter(|origin| !origin.trim().is_empty())
    {
        Some(origin) => CorsLayer::new()
            .allow_origin(
                origin
                    .parse::<HeaderValue>()
                    .expect("valid CORS_ALLOW_ORIGIN"),
            )
            .allow_methods(Any)
            .allow_headers(Any),
        None => CorsLayer::permissive(),
    };

    let state = AppState {
        requests: Arc::new(RwLock::new(HashMap::new())),
        provider: Arc::new(provider),
        ttl: ChronoDuration::seconds(ttl_seconds),
        mock,
    };
    spawn_cleanup(state.clone());

    let app = Router::new()
        .route("/healthz", get(healthz))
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
        .layer(TraceLayer::new_for_http())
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
            model: payload.model.clone(),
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
                currency: "CNY",
            },
            next_event_id: 0,
            events_cache: Vec::new(),
            cancel_requested: false,
            close_requested: false,
        }),
        events,
        cancel: CancellationToken::new(),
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
        reserved_amount: 0,
    };
    let request_id_for_task = request_id.clone();
    tokio::spawn(async move {
        if run_generation(state, entry).await.is_err() {
            error!(request_id = %request_id_for_task, "generation failed");
        }
    });
    let _ = headers;
    (StatusCode::ACCEPTED, Json(accepted)).into_response()
}

async fn get_quick_ask(State(state): State<AppState>, Path(request_id): Path<String>) -> Response {
    let Some(entry) = find_request(&state, &request_id).await else {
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

async fn heartbeat(State(state): State<AppState>, Path(request_id): Path<String>) -> Response {
    let Some(entry) = find_request(&state, &request_id).await else {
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
) -> Response {
    let Some(entry) = find_request(&state, &request_id).await else {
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
) -> Response {
    let Some(entry) = find_request(&state, &request_id).await else {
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
    let data = entry.inner.lock().await;
    (StatusCode::OK, Json(status_value(&entry, &data))).into_response()
}

async fn stream_events(
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(entry) = find_request(&state, &request_id).await else {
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
    {
        let mut data = entry.inner.lock().await;
        if data.close_requested
            || data.cancel_requested
            || data.content_status != ContentStatus::Available
        {
            return Ok(());
        }
        data.status = RequestStatus::Running;
        let _ = emit_locked(
            &entry,
            &mut data,
            "running",
            json!({"request_id": entry.id, "status": "running"}),
        );
    }
    let snapshot = {
        let data = entry.inner.lock().await;
        ProviderRequest {
            model: if data.model.trim().is_empty() {
                state.provider.model.clone()
            } else {
                data.model.clone()
            },
            question: data.question.clone().unwrap_or_default(),
            selected_text: data.selected_text.clone(),
            context_text: data.context_text.clone(),
            images: data.images.clone(),
            history: data.history.clone(),
            max_output_tokens: data.max_output_tokens,
        }
    };
    let result = if state.mock || state.provider.api_key.is_none() {
        if !state.mock && state.provider.api_key.is_none() {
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
        state.provider.stream_chat(snapshot, entry.clone()).await
    };
    if let Err(error) = result {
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
        return Ok(());
    }
    let mut data = entry.inner.lock().await;
    if data.content_status == ContentStatus::Available
        && !data.close_requested
        && data.status != RequestStatus::Cancelled
    {
        data.status = RequestStatus::Completed;
        data.finished_at = Some(Utc::now());
        let usage = data.usage.clone();
        let _ = emit_locked(
            &entry,
            &mut data,
            "completed",
            json!({"request_id": entry.id, "status": "completed", "usage": usage}),
        );
    }
    Ok(())
}

#[derive(Clone)]
struct ProviderRequest {
    model: String,
    question: String,
    selected_text: Option<String>,
    context_text: Option<String>,
    images: Vec<ImageInput>,
    history: Vec<HistoryTurn>,
    max_output_tokens: u32,
}

impl DeepSeekProvider {
    async fn stream_chat(
        &self,
        request: ProviderRequest,
        entry: Arc<RequestEntry>,
    ) -> Result<(), ProviderError> {
        let messages = build_messages(&request);
        let body = json!({
            "model": request.model,
            "messages": messages,
            "stream": true,
            "max_tokens": request.max_output_tokens,
            "stream_options": {"include_usage": true},
        });
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let api_key = self.api_key.as_ref().ok_or_else(|| {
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
        let interval_seconds = std::cmp::min(60, std::cmp::max(1, state.ttl.num_seconds() / 10));
        let mut ticker = time::interval(Duration::from_secs(interval_seconds as u64));
        loop {
            ticker.tick().await;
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

    #[test]
    fn builds_text_and_image_context_for_deepseek() {
        let request = ProviderRequest {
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
}
