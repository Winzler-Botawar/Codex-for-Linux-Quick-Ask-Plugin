// Mutter handles Super before a normal X11 client gets a chance to see it.
// Use GNOME's per-application shortcuts when its media-keys daemon is running.
// Never replace another app's binding, or change the user's input method.
use crate::Config;
use gtk::{
    gio::{self, prelude::*},
    glib::{self, variant::ToVariant},
};

const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const LIST: &str = "custom-keybindings";
const BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
const ACTIONS: [(&str, &str, &str); 2] = [
    ("quick-ask-pick", "Quick Ask · 选取元素", "--ask"),
    ("quick-ask-capture", "Quick Ask · 截图提问", "--capture"),
];

fn accelerator(key: &str) -> Result<String, String> {
    let (mask, letter) = super::hotkeys::parse(key)?;
    let mut value = String::new();
    for (bit, name) in [
        (1, "<Shift>"),
        (4, "<Control>"),
        (8, "<Alt>"),
        (64, "<Super>"),
    ] {
        if mask & bit != 0 {
            value.push_str(name);
        }
    }
    value.push(letter as u8 as char);
    Ok(value)
}

// GNOME also accepts the same modifiers in a different order.
fn same_binding(a: &str, b: &str) -> bool {
    fn parts(s: &str) -> Vec<String> {
        let mut parts: Vec<_> = s
            .to_ascii_lowercase()
            .replace("<ctrl>", "<control>")
            .replace("<primary>", "<control>")
            .split('>')
            .map(str::to_owned)
            .collect();
        parts.sort_unstable();
        parts
    }
    parts(a) == parts(b)
}

pub fn available() -> bool {
    if !std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|s| s.eq_ignore_ascii_case("GNOME"))
    {
        return false;
    }
    let Some(src) = gio::SettingsSchemaSource::default() else {
        return false;
    };
    if src.lookup(SCHEMA, true).is_none() || src.lookup(ENTRY, true).is_none() {
        return false;
    }
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    let daemon = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.gnome.SettingsDaemon.MediaKeys",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        900,
        gio::Cancellable::NONE,
    );
    daemon.is_ok_and(|r| r.get::<(bool,)>() == Some((true,)))
        && gio::Settings::new(SCHEMA).is_writable(LIST)
}
fn paths(root: &gio::Settings) -> Vec<String> {
    root.strv(LIST).iter().map(|v| v.to_string()).collect()
}
fn command(flag: &str) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!(
        "{} {flag}",
        glib::shell_quote(exe.as_os_str()).to_string_lossy()
    ))
}
pub fn apply(cfg: Option<&Config>) -> Result<(), String> {
    let root = gio::Settings::new(SCHEMA);
    let mut list = paths(&root);
    let original = list.clone();
    let mut rows = vec![];
    let keys = cfg.map(|c| [&c.ask_key, &c.capture_key]);
    for (i, (id, name, flag)) in ACTIONS.iter().enumerate() {
        let path = format!("{BASE}{id}/");
        let entry = gio::Settings::with_path(ENTRY, &path);
        let cmd = command(flag)?;
        let owner = entry.string("command");
        if !owner.is_empty() && owner.as_str() != cmd {
            if cfg.is_none() {
                continue;
            }
            return Err(format!("{name} 的 GNOME 快捷键条目已被其他程序使用"));
        }
        if let Some(keys) = keys {
            let binding = accelerator(keys[i])?;
            for other in &original {
                if !other.starts_with(BASE)
                    || !other.ends_with('/')
                    || ACTIONS.iter().any(|a| other == &format!("{BASE}{}/", a.0))
                {
                    continue;
                }
                let current = gio::Settings::with_path(ENTRY, other).string("binding");
                if same_binding(current.as_str(), &binding) {
                    return Err(format!("{} 已被另一个 GNOME 快捷键占用", keys[i]));
                }
            }
            if !list.contains(&path) {
                list.push(path)
            }
            rows.push((entry, *name, cmd, binding));
        } else if owner.as_str() == cmd {
            list.retain(|p| p != &path);
            rows.push((entry, *name, cmd, String::new()));
        }
    }
    for (entry, name, cmd, binding) in rows {
        entry.delay();
        if cfg.is_some() {
            for (key, value) in [
                ("name", name),
                ("command", cmd.as_str()),
                ("binding", binding.as_str()),
            ] {
                entry.set_string(key, value).map_err(|e| e.to_string())?;
            }
        } else {
            for key in ["name", "binding", "command"] {
                entry.reset(key)
            }
        }
        entry.apply();
    }
    if original != list {
        root.set_strv(LIST, list.as_slice())
            .map_err(|e| e.to_string())?;
    }
    gio::Settings::sync();
    Ok(())
}
#[test]
fn modifiers() {
    assert!(same_binding("<Super><Shift>Q", "<Shift><Super>q"));
    assert!(!same_binding("<Super>q", "<Shift><Super>q"));
    assert_eq!(accelerator("Shift+Win+Q").unwrap(), "<Shift><Super>q");
    assert_eq!(accelerator("Ctrl+Alt+X").unwrap(), "<Control><Alt>x");
}
