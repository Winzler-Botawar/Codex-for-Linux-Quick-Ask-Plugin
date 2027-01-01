use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::http::{HeaderMap, StatusCode};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{Duration, Utc};
use lettre::{
    message::{header::ContentType, Mailbox},
    transport::smtp::authentication::Credentials,
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};
use rand_core::{OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

pub mod billing;
mod registration;
pub mod usage;

const ACCESS_TTL_MINUTES: i64 = 15;
const REFRESH_TTL_DAYS: i64 = 30;
const EMAIL_CONFIRM_TTL_HOURS: i64 = 24;

#[derive(Clone)]
pub struct AuthStore {
    conn: Arc<Mutex<Connection>>,
    registrations: Arc<Mutex<registration::Registrations>>,
    pub required: bool,
    pub email_confirmation_required: bool,
    mailer: Option<EmailSender>,
}

#[derive(Clone)]
pub struct EmailSender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    public_base_url: String,
}

impl EmailSender {
    pub fn from_env() -> Result<Option<Self>, String> {
        let Some(host) = std::env::var("SMTP_HOST")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(None);
        };
        let username =
            std::env::var("SMTP_USERNAME").map_err(|_| "SMTP_USERNAME 未配置".to_string())?;
        let password =
            std::env::var("SMTP_PASSWORD").map_err(|_| "SMTP_PASSWORD 未配置".to_string())?;
        let from = std::env::var("SMTP_FROM")
            .map_err(|_| "SMTP_FROM 未配置".to_string())?
            .parse::<Mailbox>()
            .map_err(|error| format!("SMTP_FROM 无效: {error}"))?;
        let public_base_url =
            std::env::var("PUBLIC_BASE_URL").map_err(|_| "PUBLIC_BASE_URL 未配置".to_string())?;
        let port = std::env::var("SMTP_PORT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(587);
        let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
            .map_err(|error| format!("SMTP 地址无效: {error}"))?
            .port(port)
            .credentials(Credentials::new(username, password))
            .build();
        Ok(Some(Self {
            transport,
            from,
            public_base_url: public_base_url.trim_end_matches('/').to_string(),
        }))
    }

    async fn send(&self, email: &str, subject: &str, body: String) -> Result<(), String> {
        let to = email
            .parse::<lettre::Address>()
            .map(|address| Mailbox::new(None, address))
            .map_err(|error| format!("收件地址无效: {error}"))?;
        let message = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body)
            .map_err(|error| format!("确认邮件生成失败: {error}"))?;
        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            self.transport.send(message),
        )
        .await
        .map_err(|_| "确认邮件发送超时".to_string())?
        .map(|_| ())
        .map_err(|error| format!("确认邮件发送失败: {error}"))
    }
}

#[derive(Clone, Debug)]
pub struct AuthContext {
    pub user_id: String,
    pub session_id: Option<String>,
    pub scopes: Option<Vec<String>>,
}

impl AuthContext {
    pub fn allows_scope(&self, required: &str) -> bool {
        self.scopes
            .as_ref()
            .map(|scopes| scopes.iter().any(|scope| scope == required))
            .unwrap_or(true)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct AccountSummary {
    pub id: String,
    pub email: String,
    pub status: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct AuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub account: AccountSummary,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct RegistrationPending {
    pub email: String,
    pub expires_in: i64,
    #[serde(skip)]
    pub user_id: String,
    #[serde(skip)]
    pub confirmation_token: String,
}

pub enum RegistrationResult {
    Immediate(AuthTokens),
    Pending(RegistrationPending),
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ApiKeySummary {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub revoked_at: Option<String>,
    pub scopes: Vec<String>,
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CreatedApiKey {
    pub summary: ApiKeySummary,
    pub secret: String,
}

#[derive(Debug)]
pub struct AuthError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub action: &'static str,
}

impl AuthError {
    fn bad(code: &'static str, message: impl Into<String>, action: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
            action,
        }
    }

    fn unauthorized(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code,
            message: message.into(),
            action: "login",
        }
    }
}

impl AuthStore {
    pub fn open(
        path: impl AsRef<Path>,
        required: bool,
        email_confirmation_required: bool,
        mailer: Option<EmailSender>,
    ) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS users (
              id TEXT PRIMARY KEY,
              email TEXT NOT NULL UNIQUE,
              password_hash TEXT NOT NULL,
              status TEXT NOT NULL DEFAULT 'normal',
              created_at TEXT NOT NULL,
              email_verified_at TEXT,
              confirmation_hash TEXT,
              confirmation_expires_at TEXT
            );
            CREATE TABLE IF NOT EXISTS sessions (
              id TEXT PRIMARY KEY,
              user_id TEXT NOT NULL REFERENCES users(id),
              access_hash TEXT NOT NULL UNIQUE,
              refresh_hash TEXT NOT NULL UNIQUE,
              created_at TEXT NOT NULL,
              access_expires_at TEXT NOT NULL,
              refresh_expires_at TEXT NOT NULL,
              revoked_at TEXT
            );
            CREATE TABLE IF NOT EXISTS api_keys (
              id TEXT PRIMARY KEY,
              user_id TEXT NOT NULL REFERENCES users(id),
              name TEXT NOT NULL,
              prefix TEXT NOT NULL,
              secret_hash TEXT NOT NULL UNIQUE,
              created_at TEXT NOT NULL,
              last_used_at TEXT,
              revoked_at TEXT,
              scopes_json TEXT NOT NULL DEFAULT '["quick_ask","models:read"]',
              expires_at TEXT
            );
            CREATE INDEX IF NOT EXISTS sessions_access_idx ON sessions(access_hash);
            CREATE INDEX IF NOT EXISTS api_keys_secret_idx ON api_keys(secret_hash);
            CREATE TABLE IF NOT EXISTS new_api_bindings (
              user_id TEXT PRIMARY KEY REFERENCES users(id),
              new_api_user_id INTEGER NOT NULL,
              token TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            "#,
        )
        .map_err(|e| e.to_string())?;
        usage::init(&conn).map_err(|e| e.to_string())?;
        billing::init(&conn).map_err(|e| e.to_string())?;
        for statement in [
            "ALTER TABLE users ADD COLUMN email_verified_at TEXT",
            "ALTER TABLE users ADD COLUMN confirmation_hash TEXT",
            "ALTER TABLE users ADD COLUMN confirmation_expires_at TEXT",
            "ALTER TABLE api_keys ADD COLUMN scopes_json TEXT NOT NULL DEFAULT '[\"quick_ask\",\"models:read\"]'",
            "ALTER TABLE api_keys ADD COLUMN expires_at TEXT",
        ] {
            let _ = conn.execute(statement, []);
        }
        // Accounts created before email confirmation was introduced remain usable.
        let _ = conn.execute(
            "UPDATE users SET email_verified_at = created_at WHERE email_verified_at IS NULL AND confirmation_hash IS NULL",
            [],
        );
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            registrations: Default::default(),
            required,
            email_confirmation_required,
            mailer,
        })
    }

    pub fn authenticate(&self, headers: &HeaderMap) -> Result<Option<AuthContext>, AuthError> {
        let Some(value) = headers.get(axum::http::header::AUTHORIZATION) else {
            if self.required {
                return Err(AuthError::unauthorized(
                    "authentication_required",
                    "请先登录或填写 Relay 密钥",
                ));
            }
            return Ok(None);
        };
        let value = value
            .to_str()
            .map_err(|_| AuthError::unauthorized("invalid_token", "访问令牌格式无效"))?;
        let token = value
            .strip_prefix("Bearer ")
            .or_else(|| value.strip_prefix("bearer "))
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| AuthError::unauthorized("invalid_token", "访问令牌格式无效"))?;
        let hash = hash_secret(token);
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::unauthorized("auth_unavailable", "认证服务暂时不可用"))?;
        let now = Utc::now();
        let now_text = now.to_rfc3339();
        let session = conn.query_row(
            "SELECT id, user_id, access_expires_at FROM sessions WHERE access_hash = ?1 AND revoked_at IS NULL",
            params![hash],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
        ).optional().map_err(db_auth)?;
        if let Some((session_id, user_id, expires)) = session {
            if expires
                .parse::<chrono::DateTime<Utc>>()
                .ok()
                .is_some_and(|date| date > now)
            {
                let status: String = conn
                    .query_row(
                        "SELECT status FROM users WHERE id = ?1",
                        params![user_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(db_auth)?
                    .unwrap_or_else(|| "deleted".into());
                check_status(&status)?;
                return Ok(Some(AuthContext {
                    user_id,
                    session_id: Some(session_id),
                    scopes: None,
                }));
            }
            let _ = conn.execute(
                "UPDATE sessions SET revoked_at = ?1 WHERE access_hash = ?2",
                params![now_text, hash],
            );
            return Err(AuthError::unauthorized(
                "token_expired",
                "登录已过期，请重新登录",
            ));
        }
        let key = conn
            .query_row(
                "SELECT id, user_id, scopes_json, expires_at FROM api_keys WHERE secret_hash = ?1 AND revoked_at IS NULL",
                params![hash],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(db_auth)?;
        if let Some((key_id, user_id, scopes_json, expires_at)) = key {
            if expires_at
                .as_deref()
                .and_then(|value| value.parse::<chrono::DateTime<Utc>>().ok())
                .is_some_and(|date| date <= now)
            {
                return Err(AuthError::unauthorized(
                    "api_key_expired",
                    "Relay 密钥已过期，请创建新密钥",
                ));
            }
            let status: String = conn
                .query_row(
                    "SELECT status FROM users WHERE id = ?1",
                    params![user_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(db_auth)?
                .unwrap_or_else(|| "deleted".into());
            check_status(&status)?;
            let _ = conn.execute(
                "UPDATE api_keys SET last_used_at = ?1 WHERE id = ?2",
                params![now_text, key_id],
            );
            let scopes = serde_json::from_str::<Vec<String>>(&scopes_json)
                .unwrap_or_else(|_| vec!["quick_ask".into(), "models:read".into()]);
            return Ok(Some(AuthContext {
                user_id,
                session_id: None,
                scopes: Some(scopes),
            }));
        }
        Err(AuthError::unauthorized(
            "invalid_token",
            "访问令牌无效或已撤销",
        ))
    }

    pub fn register(&self, email: &str, password: &str) -> Result<RegistrationResult, AuthError> {
        let email = normalize_email(email)?;
        validate_password(password)?;
        let password_hash = hash_password(password)?;
        let id = format!("acct_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let confirmation_token = random_token("qak_confirm_");
        let confirmation_hash = hash_secret(&confirmation_token);
        let confirmation_expires_at = now + Duration::hours(EMAIL_CONFIRM_TTL_HOURS);
        let verified_at = (!self.email_confirmation_required).then(|| now.to_rfc3339());
        let stored_confirmation_hash = self
            .email_confirmation_required
            .then_some(confirmation_hash.clone());
        let stored_confirmation_expires = self
            .email_confirmation_required
            .then(|| confirmation_expires_at.to_rfc3339());
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        conn.execute("INSERT INTO users (id,email,password_hash,status,created_at,email_verified_at,confirmation_hash,confirmation_expires_at) VALUES (?1,?2,?3,'normal',?4,?5,?6,?7)", params![id, email, password_hash, now.to_rfc3339(), verified_at, stored_confirmation_hash, stored_confirmation_expires]).map_err(|e| if e.to_string().contains("UNIQUE") { AuthError { status: StatusCode::CONFLICT, code: "account_exists", message: "该邮箱已注册".into(), action: "login" } } else { AuthError::bad("auth_unavailable", e.to_string(), "retry") })?;
        if !self.email_confirmation_required {
            return issue_tokens(&conn, id, email, "normal").map(RegistrationResult::Immediate);
        }
        Ok(RegistrationResult::Pending(RegistrationPending {
            email,
            expires_in: EMAIL_CONFIRM_TTL_HOURS * 60 * 60,
            user_id: id,
            confirmation_token,
        }))
    }

    pub async fn send_confirmation(&self, email: &str, token: &str) -> Result<(), AuthError> {
        self.reserve_mail(email)?;
        let base = self
            .mailer
            .as_ref()
            .map(|m| m.public_base_url.as_str())
            .unwrap_or_default();
        let link = format!("{base}/v1/auth/confirm?token={token}");
        self.send_email(email, "确认你的 Quick Ask 账户", format!("你好，\n\n请打开下面的链接确认 Quick Ask 账户邮箱。\n\n{link}\n\n链接 24 小时内有效。如果这不是你的操作，可以忽略此邮件。\n")).await
    }

    async fn send_email(&self, email: &str, subject: &str, body: String) -> Result<(), AuthError> {
        let Some(mailer) = &self.mailer else {
            return Err(AuthError {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "email_delivery_unavailable",
                message: "确认邮件服务尚未配置，请稍后重试".into(),
                action: "retry",
            });
        };
        mailer
            .send(email, subject, body)
            .await
            .map_err(|_| AuthError {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "email_delivery_failed",
                message: "确认邮件发送失败，请稍后重试".into(),
                action: "retry",
            })
    }

    pub fn confirm_email(&self, token: &str) -> Result<String, AuthError> {
        let hash = hash_secret(token);
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let row = conn
            .query_row(
                "SELECT id,email,email_verified_at,confirmation_expires_at FROM users WHERE confirmation_hash = ?1",
                params![hash],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, Option<String>>(3)?)),
            )
            .optional()
            .map_err(db_auth)?;
        let Some((id, email, verified_at, expires_at)) = row else {
            return Err(AuthError::bad(
                "invalid_confirmation_token",
                "确认链接无效",
                "request_new_link",
            ));
        };
        if verified_at.is_some() {
            return Ok(email);
        }
        let expired = expires_at
            .and_then(|value| value.parse::<chrono::DateTime<Utc>>().ok())
            .is_none_or(|value| value <= Utc::now());
        if expired {
            return Err(AuthError {
                status: StatusCode::GONE,
                code: "confirmation_token_expired",
                message: "确认链接已过期，请重新发送确认邮件".into(),
                action: "request_new_link",
            });
        }
        conn.execute(
            "UPDATE users SET email_verified_at = ?1, confirmation_hash = NULL, confirmation_expires_at = NULL WHERE id = ?2",
            params![Utc::now().to_rfc3339(), id],
        )
        .map_err(db_auth)?;
        Ok(email)
    }

    pub fn remove_unverified(&self, user_id: &str) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        conn.execute(
            "DELETE FROM users WHERE id = ?1 AND email_verified_at IS NULL",
            params![user_id],
        )
        .map(|_| ())
        .map_err(db_auth)
    }

    pub fn login(&self, email: &str, password: &str) -> Result<AuthTokens, AuthError> {
        let email = normalize_email(email)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let row = conn
            .query_row(
                "SELECT id, password_hash, status, email_verified_at FROM users WHERE email = ?1",
                params![email],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(db_auth)?;
        let Some((id, stored, status, verified_at)) = row else {
            return Err(AuthError::unauthorized(
                "invalid_credentials",
                "邮箱或密码错误",
            ));
        };
        let parsed = PasswordHash::new(&stored)
            .map_err(|_| AuthError::unauthorized("invalid_credentials", "邮箱或密码错误"))?;
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_err()
        {
            return Err(AuthError::unauthorized(
                "invalid_credentials",
                "邮箱或密码错误",
            ));
        }
        if self.email_confirmation_required && verified_at.is_none() {
            return Err(AuthError {
                status: StatusCode::FORBIDDEN,
                code: "email_verification_required",
                message: "请先确认邮箱后再登录".into(),
                action: "verify_email",
            });
        }
        check_status(&status)?;
        issue_tokens(&conn, id, email, &status)
    }

    // Web sessions use the original refresh expiry. Reloads never rotate tokens or
    // create another session, so multiple tabs can share a single login.
    pub fn web_session(
        &self,
        token: &str,
    ) -> Result<Option<(AccountSummary, AuthContext)>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let row = conn
            .query_row(
                "SELECT s.id, s.refresh_expires_at, u.id, u.email, u.status
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.refresh_hash = ?1 AND s.revoked_at IS NULL",
                params![hash_secret(token)],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        AccountSummary {
                            id: r.get(2)?,
                            email: r.get(3)?,
                            status: r.get(4)?,
                        },
                    ))
                },
            )
            .optional()
            .map_err(db_auth)?;
        let Some((session_id, expires, account)) = row else {
            return Ok(None);
        };
        if expires
            .parse::<chrono::DateTime<Utc>>()
            .ok()
            .is_none_or(|expiry| expiry <= Utc::now())
        {
            return Ok(None);
        }
        check_status(&account.status)?;
        let context = AuthContext {
            user_id: account.id.clone(),
            session_id: Some(session_id),
            scopes: None,
        };
        Ok(Some((account, context)))
    }

    pub fn end_web_session(&self, token: &str) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        conn.execute(
            "UPDATE sessions SET revoked_at = ?1 WHERE refresh_hash = ?2 AND revoked_at IS NULL",
            params![Utc::now().to_rfc3339(), hash_secret(token)],
        )
        .map_err(db_auth)?;
        Ok(())
    }

    pub fn refresh(&self, refresh_token: &str) -> Result<AuthTokens, AuthError> {
        let hash = hash_secret(refresh_token);
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let row = conn.query_row("SELECT id,user_id,refresh_expires_at FROM sessions WHERE refresh_hash = ?1 AND revoked_at IS NULL", params![hash], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))).optional().map_err(db_auth)?;
        let Some((session_id, user_id, expires)) = row else {
            return Err(AuthError::unauthorized(
                "invalid_token",
                "刷新令牌无效或已撤销",
            ));
        };
        let now = Utc::now();
        if expires
            .parse::<chrono::DateTime<Utc>>()
            .ok()
            .is_none_or(|date| date <= now)
        {
            let _ = conn.execute(
                "UPDATE sessions SET revoked_at = ?1 WHERE id = ?2",
                params![now.to_rfc3339(), session_id],
            );
            return Err(AuthError::unauthorized(
                "token_expired",
                "刷新令牌已过期，请重新登录",
            ));
        }
        let email: String = conn
            .query_row(
                "SELECT email FROM users WHERE id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .map_err(db_auth)?;
        let status: String = conn
            .query_row(
                "SELECT status FROM users WHERE id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .map_err(db_auth)?;
        check_status(&status)?;
        let _ = conn.execute(
            "UPDATE sessions SET revoked_at = ?1 WHERE id = ?2",
            params![now.to_rfc3339(), session_id],
        );
        issue_tokens(&conn, user_id, email, &status)
    }

    pub fn logout(&self, auth: &AuthContext) {
        if let Some(session_id) = &auth.session_id {
            if let Ok(conn) = self.conn.lock() {
                let _ = conn.execute(
                    "UPDATE sessions SET revoked_at = ?1 WHERE id = ?2",
                    params![Utc::now().to_rfc3339(), session_id],
                );
            }
        }
    }

    pub fn get_new_api_binding(&self, user_id: &str) -> Result<Option<(i64, String)>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        conn.query_row(
            "SELECT new_api_user_id, token FROM new_api_bindings WHERE user_id = ?1",
            params![user_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(db_auth)
    }

    pub fn save_new_api_binding(
        &self,
        user_id: &str,
        new_api_user_id: i64,
        token: &str,
    ) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        conn.execute(
            "INSERT INTO new_api_bindings(user_id,new_api_user_id,token,created_at) VALUES(?1,?2,?3,?4) ON CONFLICT(user_id) DO UPDATE SET new_api_user_id=excluded.new_api_user_id, token=excluded.token",
            params![user_id, new_api_user_id, token, Utc::now().to_rfc3339()],
        )
        .map(|_| ())
        .map_err(db_auth)
    }

    pub fn create_api_key(
        &self,
        auth: &AuthContext,
        name: &str,
        requested_scopes: &[String],
        expires_at: Option<&str>,
    ) -> Result<CreatedApiKey, AuthError> {
        self.create_api_key_inner(auth, name, requested_scopes, expires_at, None)
    }

    pub fn create_api_key_with_secret(
        &self,
        auth: &AuthContext,
        name: &str,
        requested_scopes: &[String],
        expires_at: Option<&str>,
        secret: &str,
    ) -> Result<CreatedApiKey, AuthError> {
        self.create_api_key_inner(auth, name, requested_scopes, expires_at, Some(secret))
    }

    fn create_api_key_inner(
        &self,
        auth: &AuthContext,
        name: &str,
        requested_scopes: &[String],
        expires_at: Option<&str>,
        secret_override: Option<&str>,
    ) -> Result<CreatedApiKey, AuthError> {
        let name = if name.trim().is_empty() {
            "Quick Ask Desktop"
        } else {
            name.trim()
        };
        if name.chars().count() > 80 {
            return Err(AuthError::bad(
                "invalid_request",
                "密钥名称不能超过 80 个字符",
                "none",
            ));
        }
        let scopes = if requested_scopes.is_empty() {
            vec!["quick_ask".to_string(), "models:read".to_string()]
        } else {
            requested_scopes.to_vec()
        };
        if scopes
            .iter()
            .any(|scope| !matches!(scope.as_str(), "quick_ask" | "models:read"))
        {
            return Err(AuthError::bad("invalid_scope", "密钥权限不受支持", "none"));
        }
        let expires_at = expires_at
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                let parsed = value.parse::<chrono::DateTime<Utc>>().map_err(|_| {
                    AuthError::bad("invalid_request", "密钥过期时间格式无效", "none")
                })?;
                if parsed <= Utc::now() {
                    return Err(AuthError::bad(
                        "invalid_request",
                        "密钥过期时间必须晚于当前时间",
                        "none",
                    ));
                }
                Ok::<String, AuthError>(parsed.to_rfc3339())
            })
            .transpose()?;
        let secret = secret_override
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| random_token("qak_live_"));
        let prefix = secret.chars().take(18).collect::<String>();
        let summary = ApiKeySummary {
            id: format!("key_{}", Uuid::new_v4().simple()),
            name: name.into(),
            prefix,
            created_at: Utc::now().to_rfc3339(),
            last_used_at: None,
            revoked_at: None,
            scopes: scopes.clone(),
            expires_at: expires_at.clone(),
        };
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let scopes_json = serde_json::to_string(&scopes)
            .map_err(|_| AuthError::bad("auth_unavailable", "密钥权限保存失败", "retry"))?;
        conn.execute("INSERT INTO api_keys (id,user_id,name,prefix,secret_hash,created_at,scopes_json,expires_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![summary.id, auth.user_id, summary.name, summary.prefix, hash_secret(&secret), summary.created_at, scopes_json, summary.expires_at]).map_err(db_auth)?;
        Ok(CreatedApiKey { summary, secret })
    }

    pub fn list_api_keys(&self, auth: &AuthContext) -> Result<Vec<ApiKeySummary>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let mut stmt = conn.prepare("SELECT id,name,prefix,created_at,last_used_at,revoked_at,scopes_json,expires_at FROM api_keys WHERE user_id = ?1 ORDER BY created_at DESC").map_err(db_auth)?;
        let rows = stmt
            .query_map(params![auth.user_id], |row| {
                Ok(ApiKeySummary {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    prefix: row.get(2)?,
                    created_at: row.get(3)?,
                    last_used_at: row.get(4)?,
                    revoked_at: row.get(5)?,
                    scopes: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(6)?)
                        .unwrap_or_else(|_| vec!["quick_ask".into(), "models:read".into()]),
                    expires_at: row.get(7)?,
                })
            })
            .map_err(db_auth)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_auth)
    }

    pub fn revoke_api_key(&self, auth: &AuthContext, key_id: &str) -> Result<bool, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry"))?;
        let count = conn.execute("UPDATE api_keys SET revoked_at = ?1 WHERE id = ?2 AND user_id = ?3 AND revoked_at IS NULL", params![Utc::now().to_rfc3339(), key_id, auth.user_id]).map_err(db_auth)?;
        Ok(count > 0)
    }
}

fn issue_tokens(
    conn: &Connection,
    user_id: String,
    email: String,
    status: &str,
) -> Result<AuthTokens, AuthError> {
    let access = random_token("qak_access_");
    let refresh = random_token("qak_refresh_");
    let now = Utc::now();
    conn.execute("INSERT INTO sessions (id,user_id,access_hash,refresh_hash,created_at,access_expires_at,refresh_expires_at) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![format!("sess_{}", Uuid::new_v4().simple()), user_id, hash_secret(&access), hash_secret(&refresh), now.to_rfc3339(), (now + Duration::minutes(ACCESS_TTL_MINUTES)).to_rfc3339(), (now + Duration::days(REFRESH_TTL_DAYS)).to_rfc3339()]).map_err(db_auth)?;
    Ok(AuthTokens {
        access_token: access,
        refresh_token: refresh,
        token_type: "Bearer",
        expires_in: ACCESS_TTL_MINUTES * 60,
        account: AccountSummary {
            id: user_id,
            email,
            status: status.into(),
        },
    })
}

fn normalize_email(email: &str) -> Result<String, AuthError> {
    let value = email.trim().to_lowercase();
    if value.len() < 5
        || value.len() > 254
        || !value.contains('@')
        || value.starts_with('@')
        || value.ends_with('@')
    {
        return Err(AuthError::bad("invalid_request", "请输入有效邮箱", "none"));
    }
    Ok(value)
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    if password.chars().count() < 8 || password.chars().count() > 128 {
        return Err(AuthError::bad(
            "invalid_request",
            "密码长度应为 8 到 128 个字符",
            "none",
        ));
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String, AuthError> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|hash| hash.to_string())
        .map_err(|_| AuthError::bad("auth_unavailable", "密码处理失败", "retry"))
}

fn random_token(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    format!("{}{}", prefix, URL_SAFE_NO_PAD.encode(bytes))
}

fn hash_secret(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

fn check_status(status: &str) -> Result<(), AuthError> {
    match status {
        "normal" | "rate_limited" => Ok(()),
        "temporarily_frozen" | "pending_review" => Err(AuthError {
            status: StatusCode::LOCKED,
            code: "account_frozen",
            message: "账户暂时不可用，请完成审核后重试".into(),
            action: "contact_support",
        }),
        "permanently_banned" => Err(AuthError {
            status: StatusCode::FORBIDDEN,
            code: "account_banned",
            message: "账户已被永久封禁".into(),
            action: "contact_support",
        }),
        _ => Err(AuthError {
            status: StatusCode::FORBIDDEN,
            code: "account_deactivated",
            message: "账户已注销或不存在".into(),
            action: "contact_support",
        }),
    }
}

fn db_auth(error: impl std::fmt::Display) -> AuthError {
    AuthError::bad("auth_unavailable", error.to_string(), "retry")
}
