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
    pub relay_model: String,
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
            relay_model: String::new(),
            token: String::new(),
            refresh_token: String::new(),
            remember: false,
            ask_key: "Shift+Win+Q".into(),
            context: !cfg!(windows),
            autostart: false,
        }
    }
}
#[cfg(windows)]
pub fn root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData/Local")))
        .expect("无法定位当前用户的配置目录")
}
#[cfg(target_os = "linux")]
pub fn root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".config"))
}
pub fn dir() -> PathBuf {
    root().join("quick-ask-desktop")
}
pub(crate) fn atomic(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = NamedTempFile::new_in(p.parent().unwrap()).map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    f.persist(p).map_err(|e| e.to_string())?;
    Ok(())
}
impl Config {
    pub fn load() -> Self {
        let config: Self = fs::read(dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        #[cfg(windows)]
        let config = Self {
            token: crate::win::unprotect(&config.token).unwrap_or_default(),
            ..config
        };
        config.migrate()
    }
    fn migrate(mut self) -> Self {
        let config = &mut self;
        if config.provider == "relay"
            && config.relay_model.is_empty()
            && config.endpoint.trim_end_matches('/') == RELAY_ENDPOINT
        {
            config.relay_model = std::mem::take(&mut config.model);
            config.token.clear();
            config.refresh_token.clear();
            config.endpoint = Self::default().endpoint;
        }
        self
    }
    pub fn check(&self) -> Result<(), String> {
        match self.provider.as_str() {
            "codex" | "relay" => Ok(()),
            "api" if self.model.trim().is_empty() => Err("请填写模型名称".into()),
            "api" => check_endpoint(&self.endpoint),
            _ => Err("未知模型来源".into()),
        }
    }
    pub fn write(&self) -> Result<(), String> {
        self.check()?;
        let mut saved = self.clone();
        // Only compatible service credentials live in settings.json.
        // The desktop key is stored independently and never sent to the UI.
        saved.refresh_token.clear();
        #[cfg(windows)]
        {
            saved.token = crate::win::protect(&saved.token)?;
            return crate::win::save_settings(
                &serde_json::to_vec_pretty(&saved).unwrap(),
                self.autostart,
            );
        }
        #[cfg(target_os = "linux")]
        {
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

#[cfg(windows)]
#[test]
fn windows_defaults_are_selection_only() {
    let config: Config = serde_json::from_str("{}").unwrap();
    assert!(!config.context && !config.autostart);
    assert_eq!(config.ask_key, "Shift+Win+Q");
    assert_eq!(config.provider, "codex");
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
fn migration_isolates_relay_and_custom_credentials() {
    let old = Config {
        provider: "relay".into(),
        endpoint: RELAY_ENDPOINT.into(),
        model: "deepseek-flash".into(),
        token: "legacy".into(),
        refresh_token: "legacy".into(),
        ..Config::default()
    }
    .migrate();
    assert_eq!(old.relay_model, "deepseek-flash");
    assert!(old.token.is_empty() && old.refresh_token.is_empty());
    let custom = Config {
        token: "custom".into(),
        model: "other".into(),
        ..old
    }
    .migrate();
    assert_eq!(custom.token, "custom");
    assert_eq!(custom.model, "other");
    assert_eq!(custom.relay_model, "deepseek-flash");
}
