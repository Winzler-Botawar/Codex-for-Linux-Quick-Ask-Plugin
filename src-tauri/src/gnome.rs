// Mutter handles Super before a normal X11 client gets a chance to see it.
// Use GNOME's per-application shortcuts when its media-keys daemon is running.
// Never replace another app's binding, or change the user's input method.
use gtk::{
    gio::{self, prelude::*},
    glib::{self, variant::ToVariant},
};
use std::path::Path;

const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const LIST: &str = "custom-keybindings";
const BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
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
fn owned(command: &str, exe: &Path, flag: &str) -> bool {
    glib::shell_parse_argv(command)
        .is_ok_and(|args| args.len() == 2 && args[0] == exe.as_os_str() && args[1] == flag)
}

// A previous version may have left a shortcut behind after an abnormal
// exit. Its reserved path alone is not proof that we still own the command.
fn remove_owned(root: &gio::Settings, path: &str, exe: &Path, flag: &str) -> Result<(), String> {
    let entry = gio::Settings::with_path(ENTRY, path);
    if !owned(entry.string("command").as_str(), exe, flag) {
        return Ok(());
    }
    let mut list = paths(root);
    if list.iter().any(|p| p == path) {
        list.retain(|p| p != path);
        root.set_strv(LIST, list.as_slice())
            .map_err(|e| e.to_string())?;
    }
    entry.delay();
    for key in ["name", "binding", "command"] {
        entry.reset(key);
    }
    entry.apply();
    gio::Settings::sync();
    Ok(())
}

pub fn apply(key: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = gio::Settings::new(SCHEMA);
    let path = format!("{BASE}quick-ask-pick/");
    let Some(key) = key else {
        return remove_owned(&root, &path, &exe, "--ask");
    };
    remove_owned(
        &root,
        &format!("{BASE}quick-ask-capture/"),
        &exe,
        "--capture",
    )?;

    let binding = accelerator(key)?;
    let entry = gio::Settings::with_path(ENTRY, &path);
    let current = entry.string("command");
    if !current.is_empty() && !owned(current.as_str(), &exe, "--ask") {
        return Err("快速提问的 GNOME 快捷键条目已被其他程序使用".into());
    }
    let mut list = paths(&root);
    for other in &list {
        if other == &path || !other.starts_with(BASE) || !other.ends_with('/') {
            continue;
        }
        let current = gio::Settings::with_path(ENTRY, other).string("binding");
        if same_binding(current.as_str(), &binding) {
            return Err(format!("{key} 已被另一个 GNOME 快捷键占用"));
        }
    }
    let command = format!(
        "{} --ask",
        glib::shell_quote(exe.as_os_str()).to_string_lossy()
    );
    entry.delay();
    for (field, value) in [
        ("name", "Quick Ask · 快速提问"),
        ("command", command.as_str()),
        ("binding", binding.as_str()),
    ] {
        entry.set_string(field, value).map_err(|e| e.to_string())?;
    }
    entry.apply();
    if !list.contains(&path) {
        list.push(path);
        root.set_strv(LIST, list.as_slice())
            .map_err(|e| e.to_string())?;
    }
    gio::Settings::sync();
    Ok(())
}

#[test]
fn ownership_requires_the_same_executable_and_action() {
    let exe = Path::new("/opt/App Name/quick-ask");
    assert!(owned(
        "'/opt/App Name/quick-ask' --capture",
        exe,
        "--capture"
    ));
    assert!(!owned("'/opt/App Name/quick-ask' --ask", exe, "--capture"));
    assert!(!owned("/other/quick-ask --capture", exe, "--capture"));
    assert!(!owned(
        "'/opt/App Name/quick-ask' --capture extra",
        exe,
        "--capture"
    ));
    assert!(!owned("", exe, "--capture"));
}

#[test]
fn modifiers() {
    assert!(same_binding("<Super><Shift>Q", "<Shift><Super>q"));
    assert!(!same_binding("<Super>q", "<Shift><Super>q"));
    assert_eq!(accelerator("Shift+Win+Q").unwrap(), "<Shift><Super>q");
    assert_eq!(accelerator("Ctrl+Alt+X").unwrap(), "<Control><Alt>x");
}
