use super::*;
use std::{
    collections::HashMap,
    time::{Duration as StdDuration, Instant},
};

const LIFETIME: StdDuration = StdDuration::from_secs(600);
const COOLDOWN: StdDuration = StdDuration::from_secs(60);
const MAX_SENDS_PER_MINUTE: usize = 10;

#[derive(serde::Serialize)]
pub struct Challenge {
    challenge_id: String,
    expires_in: u64,
    retry_after: u64,
}

struct PendingCode {
    id: String,
    digest: String,
    expires: Instant,
    remaining: u8,
}

#[derive(Default)]
pub(super) struct Registrations {
    pending: HashMap<String, PendingCode>,
    sends: HashMap<String, Instant>,
}

fn unavailable() -> AuthError {
    AuthError::bad("auth_unavailable", "认证服务暂时不可用", "retry")
}

fn conflict() -> AuthError {
    AuthError {
        status: StatusCode::CONFLICT,
        code: "account_exists",
        message: "该邮箱已注册，请直接登录".into(),
        action: "login",
    }
}

fn generate_code() -> String {
    loop {
        let n = OsRng.next_u32();
        if n < (u32::MAX / 1_000_000) * 1_000_000 {
            return format!("{:06}", n % 1_000_000);
        }
    }
}

impl Registrations {
    // Reserve before awaiting SMTP. The old code stays valid if the resend fails.
    fn reserve(&mut self, email: &str, now: Instant) -> Result<(), AuthError> {
        self.pending.retain(|_, item| item.expires > now);
        self.sends.retain(|_, until| *until > now);
        if self.sends.contains_key(email) || self.sends.len() >= MAX_SENDS_PER_MINUTE {
            return Err(AuthError {
                status: StatusCode::TOO_MANY_REQUESTS,
                code: "rate_limited",
                message: "发送过于频繁，请在一分钟后重试".into(),
                action: "retry",
            });
        }
        self.sends.insert(email.into(), now + COOLDOWN);
        Ok(())
    }

    fn activate(&mut self, email: String, code: &str, now: Instant) -> Challenge {
        let id = random_token("chal_");
        self.pending.insert(
            email,
            PendingCode {
                digest: hash_secret(&format!("{id}:{code}")),
                id: id.clone(),
                expires: now + LIFETIME,
                remaining: 5,
            },
        );
        Challenge {
            challenge_id: id,
            expires_in: LIFETIME.as_secs(),
            retry_after: COOLDOWN.as_secs(),
        }
    }

    fn consume(
        &mut self,
        email: &str,
        id: &str,
        code: &str,
        now: Instant,
    ) -> Result<(), AuthError> {
        let item = self
            .pending
            .get_mut(email)
            .filter(|item| item.id == id && item.expires > now)
            .ok_or_else(|| {
                AuthError::bad(
                    "challenge_expired",
                    "验证码已失效，请重新发送",
                    "request_new_code",
                )
            })?;
        if code.len() != 6
            || !code.bytes().all(|b| b.is_ascii_digit())
            || hash_secret(&format!("{id}:{code}")) != item.digest
        {
            item.remaining -= 1;
            if item.remaining == 0 {
                self.pending.remove(email);
                return Err(AuthError::bad(
                    "challenge_locked",
                    "验证码错误次数过多，请重新发送",
                    "request_new_code",
                ));
            }
            return Err(AuthError::bad(
                "invalid_code",
                "验证码不正确，请核对最新邮件",
                "retry",
            ));
        }
        self.pending.remove(email);
        Ok(())
    }
}

impl AuthStore {
    pub(super) fn reserve_mail(&self, email: &str) -> Result<(), AuthError> {
        self.registrations
            .lock()
            .map_err(|_| unavailable())?
            .reserve(email, Instant::now())
    }

    pub async fn request_code(&self, email: &str) -> Result<Challenge, AuthError> {
        let email = normalize_email(email)?;
        if email.parse::<lettre::Address>().is_err() {
            return Err(AuthError::bad("invalid_request", "请输入有效邮箱", "none"));
        }
        let exists: bool = self
            .conn
            .lock()
            .map_err(|_| unavailable())?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE email = ?1 AND
             (email_verified_at IS NOT NULL OR confirmation_hash IS NULL OR status != 'normal'))",
                params![email],
                |r| r.get(0),
            )
            .map_err(db_auth)?;
        if exists {
            return Err(conflict());
        }
        self.reserve_mail(&email)?;
        let code = generate_code();
        self.send_email(&email, "Quick Ask 注册验证码", format!(
            "你的 Quick Ask 注册验证码是\n\n{code}\n\n请在 10 分钟内返回 Quick Ask 注册窗口，输入验证码并点击「注册」。\n请勿向他人透露验证码。如果你没有申请注册，请忽略此邮件。\n"
        )).await?;
        Ok(self
            .registrations
            .lock()
            .map_err(|_| unavailable())?
            .activate(email, &code, Instant::now()))
    }

    pub fn register_verified(
        &self,
        email: &str,
        password: &str,
        id: &str,
        code: &str,
    ) -> Result<AuthTokens, AuthError> {
        let email = normalize_email(email)?;
        validate_password(password)?;
        self.registrations
            .lock()
            .map_err(|_| unavailable())?
            .consume(&email, id, code, Instant::now())?;
        let password_hash = hash_password(password)?;
        let mut conn = self.conn.lock().map_err(|_| unavailable())?;
        let tx = conn.transaction().map_err(db_auth)?;
        // An old link may have left an unverified account. Never replace an active account.
        let user_id = tx.query_row(
            "INSERT INTO users (id,email,password_hash,created_at,email_verified_at)
             VALUES (?1,?2,?3,?4,?4)
             ON CONFLICT(email) DO UPDATE SET password_hash=excluded.password_hash,
                email_verified_at=excluded.email_verified_at, confirmation_hash=NULL, confirmation_expires_at=NULL
             WHERE users.email_verified_at IS NULL AND users.confirmation_hash IS NOT NULL AND users.status='normal'
             RETURNING id",
            params![format!("acct_{}", Uuid::new_v4().simple()), email, password_hash, Utc::now().to_rfc3339()],
            |row| row.get(0)
        ).optional().map_err(db_auth)?.ok_or_else(conflict)?;
        let tokens = issue_tokens(&tx, user_id, email, "normal")?;
        tx.commit().map_err(db_auth)?;
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMAIL: &str = "user@example.com";
    const PASSWORD: &str = "test-password";

    #[test]
    fn code_is_bound_to_email_request_and_lifetime() {
        let mut codes = Registrations::default();
        let now = Instant::now();
        codes.reserve(EMAIL, now).unwrap();
        assert_eq!(
            codes.reserve(EMAIL, now).unwrap_err().status,
            StatusCode::TOO_MANY_REQUESTS
        );
        let first = codes.activate(EMAIL.into(), "010203", now);
        assert!(!serde_json::to_value(&first)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("code"));
        codes.reserve(EMAIL, now + COOLDOWN).unwrap();
        let id = codes
            .activate(EMAIL.into(), "001234", now + COOLDOWN)
            .challenge_id;
        let later = now + COOLDOWN;
        assert!(codes
            .consume(EMAIL, &first.challenge_id, "010203", later)
            .is_err());
        assert!(codes
            .consume("another@example.com", &id, "001234", later)
            .is_err());
        for _ in 0..4 {
            assert_eq!(
                codes.consume(EMAIL, &id, "010203", later).unwrap_err().code,
                "invalid_code"
            );
        }
        assert_eq!(
            codes.consume(EMAIL, &id, "1234", later).unwrap_err().code,
            "challenge_locked"
        );
        assert!(codes.consume(EMAIL, &id, "001234", later).is_err());
        let id = codes.activate(EMAIL.into(), "010203", later).challenge_id;
        assert!(codes
            .consume(EMAIL, &id, "010203", later + LIFETIME)
            .is_err());
    }

    #[test]
    fn registration_requires_code_and_cannot_replace_an_active_password() {
        let store = AuthStore::open(":memory:", true, true, None).unwrap();
        let activate = || {
            store
                .registrations
                .lock()
                .unwrap()
                .activate(EMAIL.into(), "000042", Instant::now())
                .challenge_id
        };
        let id = activate();
        assert!(store
            .register_verified(EMAIL, PASSWORD, &id, "111111")
            .is_err());
        assert_eq!(
            store
                .conn
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM users", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        let tokens = store
            .clone()
            .register_verified("User@EXAMPLE.com", PASSWORD, &id, "000042")
            .unwrap();
        assert_eq!(tokens.account.email, EMAIL);
        assert_eq!(
            store
                .register_verified(EMAIL, PASSWORD, &id, "000042")
                .unwrap_err()
                .code,
            "challenge_expired"
        );
        assert_eq!(
            store
                .register_verified(EMAIL, "other-password", &activate(), "000042")
                .unwrap_err()
                .code,
            "account_exists"
        );
        assert!(store.login(EMAIL, PASSWORD).is_ok());
    }

    #[test]
    fn completing_an_old_pending_registration_invalidates_the_link() {
        let store = AuthStore::open(":memory:", true, true, None).unwrap();
        let RegistrationResult::Pending(old) = store.register(EMAIL, "old-password").unwrap()
        else {
            panic!()
        };
        let id = store
            .registrations
            .lock()
            .unwrap()
            .activate(EMAIL.into(), "012345", Instant::now())
            .challenge_id;
        store
            .register_verified(EMAIL, PASSWORD, &id, "012345")
            .unwrap();
        assert!(store.confirm_email(&old.confirmation_token).is_err());
        assert!(store.login(EMAIL, "old-password").is_err());
        assert!(store.login(EMAIL, PASSWORD).is_ok());
    }
}
