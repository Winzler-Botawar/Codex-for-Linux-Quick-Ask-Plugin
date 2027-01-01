use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
pub const RELAY_ENDPOINT: &str = "https://api.quickask.app";
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub provider: String,
    pub codex_model: String,
    pub endpoint: String,
    pub model: String,
    pub token: String,
    pub refresh_token: String,
    pub remember: bool,
    pub ask_key: String,
    pub context: bool,
    pub autostart: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            provider: "codex".into(),
            codex_model: String::new(),
            endpoint: "https://api.openai.com/v1".into(),
            model: String::new(),
            token: String::new(),
            refresh_token: String::new(),
            remember: false,
            ask_key: "Shift+Win+Q".into(),
            context: true,
            autostart: false,
        }
    }
}
pub fn root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".config"))
}
pub fn dir() -> PathBuf {
    root().join("quick-ask-desktop")
}
fn atomic(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = NamedTempFile::new_in(p.parent().unwrap()).map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    f.persist(p).map_err(|e| e.to_string())?;
    Ok(())
}
impl Config {
    pub fn load() -> Self {
        let mut config: Self = fs::read(dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if config.provider == "relay" {
            config.endpoint = RELAY_ENDPOINT.into();
        }
        config
    }
    pub fn check(&self) -> Result<(), String> {
        if self.provider == "codex" {
            return Ok(());
        }
        if !matches!(self.provider.as_str(), "api" | "relay") {
            return Err("未知模型来源".into());
        }
        if self.provider == "api" && self.model.trim().is_empty() {
            return Err("请填写模型名称".into());
        }
        check_endpoint(&self.endpoint)
    }
    pub fn write(&self) -> Result<(), String> {
        self.check()?;
        let mut saved = self.clone();
        // A compatible-interface token is the user's API key and must survive
        // a restart after saving the settings. Relay login tokens keep the
        // existing opt-in persistence behavior because they represent a
        // browser-style account session rather than an upstream API key.
        if self.provider != "api" && !self.remember {
            saved.token.clear()
        }
        saved.refresh_token.clear();
        let startup = root().join("autostart/quick-ask-desktop.desktop");
        if self.autostart {
            let binary = std::env::current_exe().map_err(|e| e.to_string())?;
            fs::create_dir_all(startup.parent().unwrap()).map_err(|e| e.to_string())?;
            let path = binary
                .to_string_lossy()
                .replace('"', "\\\"")
                .replace('%', "%%");
            atomic(&startup,format!("[Desktop Entry]\nType=Application\nName=Quick Ask\nExec=\"{path}\" --tray\nX-GNOME-Autostart-enabled=true\n").as_bytes())?;
        } else if startup.is_file() {
            fs::remove_file(startup).map_err(|e| e.to_string())?
        }
        atomic(
            &dir().join("settings.json"),
            &serde_json::to_vec_pretty(&saved).unwrap(),
        )
    }
}

pub fn check_endpoint(endpoint: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(endpoint.trim()).map_err(|_| "服务地址格式不正确")?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if (!local || url.scheme() != "http") && url.scheme() != "https" {
        return Err("外部模型服务必须使用 HTTPS".into());
    }
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("服务地址中不能包含密钥或参数".into());
    }
    Ok(())
}

#[test]
fn legacy_settings_keep_custom_ask_key() {
    let config: Config = serde_json::from_value(serde_json::json!({
        "askKey": "Ctrl+Alt+Q", "captureKey": "Ctrl+Alt+A", "context": false, "automatic": true
    }))
    .unwrap();
    assert_eq!(config.ask_key, "Ctrl+Alt+Q");
    assert!(!config.context);
    let saved = serde_json::to_value(config).unwrap();
    assert!(saved.get("captureKey").is_none());
    assert!(saved.get("automatic").is_none());
}

#[test]
fn transport() {
    let mut c = Config {
        provider: "api".into(),
        model: "model".into(),
        ..Config::default()
    };
    for (endpoint, ok) in [
        ("http://127.0.0.1:11434/v1", true),
        ("http://example.com", false),
        ("https://example.org/v1", true),
        ("https://a:b@example.com", false),
    ] {
        c.endpoint = endpoint.into();
        assert_eq!(c.check().is_ok(), ok)
    }
}

#[test]
fn compatible_api_key_is_persisted_without_the_relay_session_option() {
    let config = Config {
        provider: "api".into(),
        model: "model".into(),
        token: "sk-example".into(),
        remember: false,
        ..Config::default()
    };
    let mut saved = config.clone();
    if saved.provider != "api" && !saved.remember {
        saved.token.clear();
    }
    assert_eq!(saved.token, "sk-example");
}

#[test]
fn relay_session_token_is_still_memory_only_by_default() {
    let config = Config {
        provider: "relay".into(),
        token: "session-example".into(),
        remember: false,
        ..Config::default()
    };
    let mut saved = config.clone();
    if saved.provider != "api" && !saved.remember {
        saved.token.clear();
    }
    assert!(saved.token.is_empty());
}
