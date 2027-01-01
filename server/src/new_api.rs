use crate::auth::{AuthError, AuthStore};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Clone)]
pub struct NewApiClient {
    client: Client,
    base_url: String,
    admin_username: String,
    admin_password: String,
    admin_token: Arc<Mutex<Option<String>>>,
}

#[derive(Clone, Debug)]
pub struct NewApiBinding {
    pub new_api_user_id: i64,
    pub token: String,
}

#[derive(Debug, Deserialize)]
struct ApiEnvelope {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    message: String,
    #[serde(default)]
    data: Value,
}

#[derive(Debug, Serialize)]
struct LoginPayload<'a> {
    username: &'a str,
    password: &'a str,
}

impl NewApiClient {
    pub fn from_env() -> Option<Self> {
        let base_url = std::env::var("NEW_API_BASE_URL")
            .ok()?
            .trim()
            .trim_end_matches('/')
            .to_string();
        let admin_username = std::env::var("NEW_API_ADMIN_USERNAME")
            .ok()
            .filter(|v| !v.trim().is_empty())?;
        let admin_password = std::env::var("NEW_API_ADMIN_PASSWORD")
            .ok()
            .filter(|v| !v.trim().is_empty())?;
        Some(Self {
            client: Client::new(),
            base_url,
            admin_username,
            admin_password,
            admin_token: Arc::new(Mutex::new(None)),
        })
    }

    async fn login(&self, username: &str, password: &str) -> Result<String, String> {
        let response = self
            .client
            .post(format!("{}/api/user/login", self.base_url))
            .json(&LoginPayload { username, password })
            .send()
            .await
            .map_err(|_| "无法连接 New API".to_string())?;
        let status = response.status();
        let body: ApiEnvelope = response
            .json()
            .await
            .map_err(|_| "New API 登录响应无效".to_string())?;
        if !status.is_success() || !body.success {
            return Err("New API 管理员认证失败".to_string());
        }
        body.data
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| "New API 登录响应缺少访问令牌".to_string())
    }

    async fn admin_token(&self) -> Result<String, String> {
        let mut guard = self.admin_token.lock().await;
        if let Some(token) = guard.as_ref() {
            return Ok(token.clone());
        }
        let token = self
            .login(&self.admin_username, &self.admin_password)
            .await?;
        *guard = Some(token.clone());
        Ok(token)
    }

    async fn admin_request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<ApiEnvelope, String> {
        let token = self.admin_token().await?;
        let mut request = self
            .client
            .request(method.clone(), format!("{}{}", self.base_url, path))
            .bearer_auth(&token);
        if let Some(body) = body.as_ref() {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|_| "无法连接 New API".to_string())?;
        if response.status() == StatusCode::UNAUTHORIZED {
            *self.admin_token.lock().await = None;
            let fresh = self.admin_token().await?;
            let mut retry = self
                .client
                .request(method, format!("{}{}", self.base_url, path))
                .bearer_auth(fresh);
            if let Some(body) = body.as_ref() {
                retry = retry.json(body);
            }
            return retry
                .send()
                .await
                .map_err(|_| "无法连接 New API".to_string())?
                .json()
                .await
                .map_err(|_| "New API 响应无效".to_string());
        }
        response
            .json()
            .await
            .map_err(|_| "New API 响应无效".to_string())
    }

    fn api_error(message: impl Into<String>) -> AuthError {
        AuthError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "new_api_unavailable",
            message: message.into(),
            action: "retry",
        }
    }

    pub async fn ensure_binding(
        &self,
        store: &AuthStore,
        user_id: &str,
        email: &str,
        password: Option<&str>,
    ) -> Result<NewApiBinding, AuthError> {
        if let Some((new_api_user_id, token)) = store
            .get_new_api_binding(user_id)
            .map_err(|error| Self::api_error(error.message))?
        {
            return Ok(NewApiBinding {
                new_api_user_id,
                token,
            });
        }

        let suffix = user_id.strip_prefix("acct_").unwrap_or(user_id);
        let username = format!("qak_{}", suffix.chars().take(16).collect::<String>());
        let searched = self
            .admin_request(
                reqwest::Method::GET,
                &format!("/api/user/search?keyword={}&p=1&size=10", username),
                None,
            )
            .await
            .map_err(Self::api_error)?;
        if searched
            .data
            .get("items")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
        {
            return Err(Self::api_error(
                "New API 已存在同名账户，但本地没有绑定记录，请联系管理员处理",
            ));
        }

        let password = password
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "Qak-{}-{}",
                    Uuid::new_v4().simple(),
                    Uuid::new_v4().simple()
                )
            });
        let created = self
            .admin_request(
                reqwest::Method::POST,
                "/api/user/",
                Some(json!({
                    "username": username,
                    "password": password,
                    "display_name": "Quick Ask User",
                    "email": email,
                    "role": 1,
                })),
            )
            .await
            .map_err(Self::api_error)?;
        if !created.success {
            let message = if created.message.trim().is_empty() {
                "New API 用户创建失败".to_string()
            } else {
                format!("New API 用户创建失败: {}", created.message)
            };
            return Err(Self::api_error(message));
        }
        let searched = self
            .admin_request(
                reqwest::Method::GET,
                &format!("/api/user/search?keyword={}&p=1&size=10", username),
                None,
            )
            .await
            .map_err(Self::api_error)?;
        let new_api_user_id = searched
            .data
            .get("items")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("id"))
            .and_then(Value::as_i64)
            .ok_or_else(|| Self::api_error("New API 用户创建后无法读取账户编号"))?;

        let user_token = self
            .login(&username, &password)
            .await
            .map_err(Self::api_error)?;
        let create_token = self
            .client
            .post(format!("{}/api/token/", self.base_url))
            .bearer_auth(&user_token)
            .json(&json!({
                "name": "Quick Ask Web",
                "unlimited_quota": false,
                "remain_quota": 0,
                "model_limits_enabled": true,
                "model_limits": "deepseek-chat",
                "group": "default",
                "expired_time": -1,
            }))
            .send()
            .await
            .map_err(|_| Self::api_error("New API 密钥创建失败"))?;
        let create_token_body: ApiEnvelope = create_token
            .json()
            .await
            .map_err(|_| Self::api_error("New API 密钥响应无效"))?;
        if !create_token_body.success {
            return Err(Self::api_error("New API 密钥创建失败"));
        }
        let tokens = self
            .client
            .get(format!("{}/api/token/?p=1&size=100", self.base_url))
            .bearer_auth(&user_token)
            .send()
            .await
            .map_err(|_| Self::api_error("无法读取 New API 密钥"))?
            .json::<ApiEnvelope>()
            .await
            .map_err(|_| Self::api_error("New API 密钥列表响应无效"))?;
        let token_id = tokens
            .data
            .get("items")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .filter(|item| {
                        item.get("name").and_then(Value::as_str) == Some("Quick Ask Web")
                    })
                    .max_by_key(|item| item.get("id").and_then(Value::as_i64).unwrap_or_default())
            })
            .and_then(|item| item.get("id"))
            .and_then(Value::as_i64)
            .ok_or_else(|| Self::api_error("New API 密钥创建后无法读取编号"))?;
        let key_body: ApiEnvelope = self
            .client
            .post(format!("{}/api/token/{}/key", self.base_url, token_id))
            .bearer_auth(&user_token)
            .send()
            .await
            .map_err(|_| Self::api_error("无法读取 New API 密钥"))?
            .json()
            .await
            .map_err(|_| Self::api_error("New API 密钥响应无效"))?;
        let token = key_body
            .data
            .get("key")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| Self::api_error("New API 密钥响应缺少密钥"))?;
        store
            .save_new_api_binding(user_id, new_api_user_id, &token)
            .map_err(|error| Self::api_error(error.message))?;
        Ok(NewApiBinding {
            new_api_user_id,
            token,
        })
    }

    pub async fn token_usage(&self, token: &str) -> Result<Value, AuthError> {
        let response = self
            .client
            .get(format!("{}/api/usage/token/", self.base_url))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| Self::api_error("无法读取 New API 余额"))?;
        let body: ApiEnvelope = response
            .json()
            .await
            .map_err(|_| Self::api_error("New API 余额响应无效"))?;
        if !body.success && body.data.is_null() {
            return Err(Self::api_error("New API 余额读取失败"));
        }
        Ok(body.data)
    }

    /// Return the models exposed by enabled New API channels in the shape the
    /// legacy Quick Ask clients already understand. This keeps the old
    /// `/v1/catalog` and `/v1/models` paths as compatibility facades while
    /// making New API the source of truth for model availability.
    pub async fn model_catalog(&self) -> Result<Vec<Value>, String> {
        let channels = self
            .admin_request(
                reqwest::Method::GET,
                "/api/channel/?p=1&page_size=100",
                None,
            )
            .await?;
        let items = channels
            .data
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(|| "New API 渠道列表响应无效".to_string())?;

        let mut models = BTreeMap::<String, (String, String)>::new();
        for channel in items {
            if channel.get("status").and_then(Value::as_i64).unwrap_or(0) != 1 {
                continue;
            }
            let provider = channel
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("New API")
                .to_string();
            let model_text = channel
                .get("models")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if model_text.trim() == "*" {
                continue;
            }
            for model in model_text
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                models
                    .entry(model.to_string())
                    .or_insert_with(|| (provider.clone(), model.to_string()));
            }
        }
        if models.is_empty() {
            return Err("New API 没有启用的模型渠道".to_string());
        }

        let pricing = self
            .admin_request(reqwest::Method::GET, "/api/option/model_pricing", None)
            .await
            .ok();
        let mut ratios = BTreeMap::<String, f64>::new();
        if let Some(pricing) = pricing {
            if let Some(entries) = pricing.data.get("entries").and_then(Value::as_array) {
                for entry in entries {
                    let Some(name) = entry.get("model_name").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Some(ratio) = entry
                        .get("effective")
                        .and_then(|v| v.get("ModelRatio"))
                        .and_then(Value::as_f64)
                    {
                        ratios.insert(name.to_string(), ratio);
                    }
                }
            }
        }

        Ok(models
            .into_iter()
            .map(|(id, (provider, _))| {
                let supports_images = {
                    let lower = id.to_lowercase();
                    lower.contains("vision")
                        || lower.contains("vl")
                        || lower.contains("image")
                        || lower.contains("multimodal")
                };
                json!({
                    "id": id,
                    "name": id,
                    "description": format!("{} 模型", provider),
                    "provider": provider,
                    "enabled": true,
                    "supports_images": supports_images,
                    "max_input_tokens": 64_000,
                    "max_output_tokens": 32_768,
                    "input_token_price": 0,
                    "output_token_price": 0,
                    "currency": "CNY",
                    "multiplier": ratios.get(&id).copied().unwrap_or(1.0),
                })
            })
            .collect())
    }
}
