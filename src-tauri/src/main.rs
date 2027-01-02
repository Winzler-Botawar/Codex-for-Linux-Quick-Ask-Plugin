#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod win;
#[cfg(target_os = "linux")]
use std::os::unix::{fs::PermissionsExt, net::UnixDatagram};
#[cfg(windows)]
use win::{capture, hotkeys};
#[cfg(target_os = "linux")]
mod badge;
mod browser_login;
#[cfg(target_os = "linux")]
mod capture;
mod config;
#[cfg(target_os = "linux")]
mod gnome;
#[cfg(target_os = "linux")]
mod hotkeys;
mod model;
mod new_api;
mod visual;
use config::Config;
#[cfg(target_os = "linux")]
use gtk::{gdk, glib};
use hotkeys::Keys;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, WebviewUrl, WebviewWindow as Window, WebviewWindowBuilder,
};
#[derive(Serialize, Clone, Default)]
struct Source {
    text: String,
    image: String,
    screen: String,
    region: String,
    context: String,
    name: String,
}
struct Session {
    config: Config,
    source: Source,
    cancel: Option<Arc<AtomicBool>>,
}
struct Desk {
    config: Mutex<Config>,
    keys: Arc<Keys>,
    sessions: Mutex<HashMap<String, Session>>,
    next: AtomicU64,
    error: Mutex<String>,
    ask_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}
// WebView2 cannot construct a window from a synchronous IPC callback.
fn deferred(f: impl FnOnce() + Send + 'static) {
    #[cfg(target_os = "linux")]
    glib::idle_add_once(f);
    #[cfg(windows)]
    std::thread::spawn(f);
}

fn local_page(u: &tauri::Url) -> bool {
    #[cfg(windows)]
    {
        matches!(u.scheme(), "http" | "https")
            && u.host_str() == Some("tauri.localhost")
            && u.port().is_none()
    }
    #[cfg(target_os = "linux")]
    {
        u.host_str() == Some("localhost")
    }
}
fn settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let r = WebviewWindowBuilder::new(app, "settings", WebviewUrl::default())
        .title("Quick Ask · 设置")
        .inner_size(740., 548.)
        .min_inner_size(630., 480.)
        .center()
        .decorations(false)
        .visible(false)
        .on_navigation(local_page)
        .build();
    if let Err(e) = r {
        #[cfg(windows)]
        if app.get_webview_window("settings").is_none() {
            win::show_error(&format!(
                "设置窗口无法打开。请检查 Microsoft Edge WebView2 运行时。\n{e}"
            ));
        }
        #[cfg(target_os = "linux")]
        eprintln!("设置窗口无法打开：{e}")
    }
}
fn notice(app: &AppHandle, msg: &str) {
    *app.state::<Desk>().error.lock().unwrap() = msg.to_owned();
    settings(app)
}
// Keep the gap between the controls transparent and click-through on X11,
// including on desktops without a compositing window manager.
#[cfg(target_os = "linux")]
fn frame_shape(win: &gtk::ApplicationWindow, w: i32, h: i32) {
    use gtk::cairo::{RectangleInt, Region};
    use gtk::prelude::WidgetExt;
    let mask = Region::create();
    let add = |x: i32, y: i32, width: i32, height: i32, r: i32| {
        if height > 2 * r {
            let _ = mask.union_rectangle(&RectangleInt::new(x, y + r, width, height - 2 * r));
        }
        for i in 0..r {
            let a = r as f64 - i as f64 - 0.5;
            let dx = (r as f64 - ((r * r) as f64 - a * a).sqrt()).round() as i32;
            for dy in [i, height - i - 1] {
                let _ = mask.union_rectangle(&RectangleInt::new(x + dx, y + dy, width - 2 * dx, 1));
            }
        }
    };
    if w == 324 && (84..=190).contains(&h) {
        add(0, 0, 108, 34, 10);
        add(192, 0, 132, 34, 10);
        add(0, 40, 324, h - 40, 22);
    } else if w > 64 && h > 64 {
        add(0, 0, w, h, 16);
    } else {
        return;
    }
    win.shape_combine_region(Some(&mask));
}
fn panel(app: &AppHandle, source: Source, point: (i32, i32)) {
    let d = app.state::<Desk>();
    if d.sessions.lock().unwrap().len() >= 10 {
        notice(app, "已有 10 个问答窗口，请先关闭一部分");
        return;
    }
    let key = format!("ask-{}", d.next.fetch_add(1, Ordering::Relaxed));
    let (w, h) = (324, 84);
    #[cfg(target_os = "linux")]
    let (x, y) = {
        let area = capture::room(point);
        let x = (point.0 + 16)
            .min(area.x() + area.width() - w - 8)
            .max(area.x());
        let y = if point.1 + 18 + h < area.y() + area.height() {
            point.1 + 16
        } else {
            (point.1 - h - 12).max(area.y())
        };
        (x, y)
    };
    // Keep the recipient fixed for the life of a panel, even if settings change.
    let mut config = d.config.lock().unwrap().clone();
    if config.provider == "relay" {
        config.endpoint = format!("{}/v1", config::RELAY_ENDPOINT);
        config.model = config.relay_model.clone();
        config.token = new_api::load().map(|a| a.key).unwrap_or_default();
    }
    d.sessions.lock().unwrap().insert(
        key.clone(),
        Session {
            config,
            source,
            cancel: None,
        },
    );
    let builder = WebviewWindowBuilder::new(app, &key, WebviewUrl::default())
        .title("Quick Ask")
        .decorations(false)
        .visible(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(true)
        .inner_size(w as f64, h as f64)
        .transparent(true)
        .min_inner_size(324., 84.)
        .on_navigation(local_page);
    #[cfg(target_os = "linux")]
    let builder = builder.position(x as f64, y as f64);
    #[cfg(windows)]
    let builder = builder.resizable(false).shadow(false);
    let build = builder.build();
    if let Err(e) = build {
        d.sessions.lock().unwrap().remove(&key);
        #[cfg(windows)]
        win::show_error(&format!(
            "浮窗创建失败。请检查 Microsoft Edge WebView2 运行时。\n{e}"
        ));
        #[cfg(target_os = "linux")]
        eprintln!("浮窗创建失败：{e}");
        return;
    }
    #[cfg(target_os = "linux")]
    if let Ok(native) = build.unwrap().gtk_window() {
        use gtk::prelude::WidgetExt;
        // X11 sends the selection click outside GTK. Present a manual
        // panel with a fresh server timestamp so Mutter focuses it.
        use gtk::prelude::{Cast, GtkWindowExt, WidgetExtManual};
        native.add_events(gdk::EventMask::PROPERTY_CHANGE_MASK);
        native.connect_map(|win| {
            if let Some(surface) = win
                .window()
                .and_then(|s| s.downcast::<gdkx11::X11Window>().ok())
            {
                let time = gdkx11::functions::x11_get_server_time(&surface);
                surface.set_user_time(time);
                win.present_with_time(time);
            }
        });
        frame_shape(&native, w, h);
        let size = std::cell::Cell::new((w, h));
        native.connect_size_allocate(move |win, alloc| {
            let next = (alloc.width(), alloc.height());
            if size.replace(next) != next {
                frame_shape(win, next.0, next.1);
            }
        });
    }
    #[cfg(windows)]
    if let Ok(window) = build {
        let _ = capture::place(&window, point, w, h, true);
    }
}
fn quick_ask(app: &AppHandle) {
    let app = app.clone();
    deferred(move || {
        if capture::busy() {
            return;
        }
        let context = app.state::<Desk>().config.lock().unwrap().context;
        capture::pick(app, context);
    });
}
fn refresh(d: &Desk, c: &Config) {
    if let Some(item) = d.ask_item.lock().unwrap().as_ref() {
        let title = if cfg!(windows) {
            "快速提问"
        } else {
            "提问快捷键"
        };
        let _ = item.set_text(format!("{title}    {}", c.ask_key));
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    config: Option<Config>,
    source: Option<Source>,
    provider: String,
    error: String,
    account: Option<new_api::Profile>,
}
#[tauri::command]
fn boot(window: Window, desk: tauri::State<'_, Desk>) -> Boot {
    let cfg = desk.config.lock().unwrap().clone();
    let list = desk.sessions.lock().unwrap();
    let s = list.get(window.label());
    let current = s.map(|s| s.config.clone()).unwrap_or_else(|| cfg.clone());
    let provider = match current.provider.as_str() {
        "codex" => "Codex CLI".into(),
        "relay" => "Quick Ask 中转站".into(),
        _ => current.model.clone(),
    };
    Boot {
        config: (window.label() == "settings").then_some(cfg),
        source: s.map(|s| s.source.clone()),
        provider,
        error: desk.error.lock().unwrap().clone(),
        account: if window.label() == "settings" {
            new_api::load().map(|a| a.profile)
        } else {
            None
        },
    }
}

#[tauri::command]
async fn open_wallet(window: Window) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("请从设置中打开钱包".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(windows)]
        {
            win::open_url("https://api.quickask.app/wallet")
        }
        #[cfg(target_os = "linux")]
        std::process::Command::new("xdg-open")
            .arg("https://api.quickask.app/wallet")
            .status()
            .ok()
            .is_some_and(|s| s.success())
    })
    .await
    .unwrap_or(false)
    .then_some(())
    .ok_or_else(|| "无法打开浏览器，请访问 https://api.quickask.app/wallet".into())
}

#[tauri::command]
async fn browser_login(window: Window) -> Result<new_api::Profile, String> {
    if window.label() != "settings" {
        return Err("请从设置中登录".into());
    }
    let pending = window
        .state::<Arc<browser_login::Pending>>()
        .inner()
        .clone();
    pending.login().await
}

#[tauri::command]
fn cancel_browser_login(window: Window) {
    if window.label() == "settings" {
        window.state::<Arc<browser_login::Pending>>().cancel();
    }
}

#[tauri::command]
async fn relay_login(
    window: Window,
    username: String,
    password: String,
    register: bool,
) -> Result<new_api::Profile, String> {
    if window.label() != "settings" {
        return Err("请从设置中登录".into());
    }
    new_api::login(&username, &password, register).await
}
#[tauri::command]
fn relay_logout(window: Window, desk: tauri::State<'_, Desk>) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("请从设置中退出".into());
    }
    new_api::logout()?;
    for session in desk.sessions.lock().unwrap().values_mut() {
        if session.config.provider == "relay" {
            session.config.token.clear();
            if let Some(cancel) = &session.cancel {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    }
    Ok(())
}
#[tauri::command]
async fn relay_models(window: Window) -> Result<Vec<serde_json::Value>, String> {
    if window.label() != "settings" {
        return Err("请从设置中同步模型".into());
    }
    new_api::models().await
}
#[tauri::command]
fn save(window: Window, desk: tauri::State<'_, Desk>, mut config: Config) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("请从设置中修改".into());
    }
    config.endpoint = config.endpoint.trim().to_string();
    config.check()?;
    let mut old = desk.config.lock().unwrap();
    desk.keys.set(&config)?;
    if let Err(e) = config.write() {
        let _ = desk.keys.set(&old);
        return Err(e);
    }
    refresh(&desk, &config);
    *old = config;
    desk.error.lock().unwrap().clear();
    Ok(())
}
#[tauri::command]
async fn compatible_models(
    window: Window,
    endpoint: String,
    token: String,
) -> Result<Vec<model::CompatibleModel>, String> {
    if window.label() != "settings" {
        return Err("请从设置中获取模型".into());
    }
    model::compatible_models(&endpoint, &token).await
}

#[tauri::command]
fn grow(window: Window, height: i32, chat: bool, compact: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let p = window.outer_position().map_err(|e| e.to_string())?;
        let width = if chat {
            400
        } else if compact {
            324
        } else {
            380
        };
        capture::place(&window, (p.x, p.y), width, height.clamp(84, 730), false)
    }
    #[cfg(target_os = "linux")]
    {
        let scale = window.scale_factor().map_err(|e| e.to_string())?;
        let pos = window
            .outer_position()
            .map_err(|e| e.to_string())?
            .to_logical::<i32>(scale);
        let a = capture::room((pos.x + 20, pos.y + 20));
        let w = if chat {
            400
        } else if compact {
            324
        } else {
            380
        };
        let h = height.clamp(84, 730).min(a.height() - 14);
        let x = pos.x.min(a.x() + a.width() - w - 6).max(a.x());
        let y = pos.y.min(a.y() + a.height() - h - 6).max(a.y());
        window
            .set_position(tauri::LogicalPosition::new(x, y))
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(w, h))
            .map_err(|e| e.to_string())
    }
}
#[tauri::command]
fn nested(window: Window, app: AppHandle, selection: String, excerpt: String) {
    let d = app.state::<Desk>();
    let list = d.sessions.lock().unwrap();
    let Some(prev) = list.get(window.label()) else {
        return;
    };
    let ctx = if prev.config.context {
        format!(
            "{:.1600}\n{:.1000}\n{:.3000}",
            prev.source.context, prev.source.text, excerpt
        )
    } else {
        String::new()
    };
    let source = Source {
        text: selection.chars().take(12000).collect(),
        context: ctx,
        name: "来自 Quick Ask".into(),
        ..Source::default()
    };
    drop(list);
    deferred(move || panel(&app, source, capture::pointer()));
}
#[tauri::command]
fn preferences(app: AppHandle) {
    deferred(move || settings(&app));
}
#[tauri::command]
fn stop(window: Window, desk: tauri::State<'_, Desk>) {
    if let Some(s) = desk.sessions.lock().unwrap().get_mut(window.label()) {
        if let Some(cancel) = s.cancel.take() {
            cancel.store(true, Ordering::Relaxed)
        }
    }
}
#[tauri::command]
async fn ask(
    window: Window,
    app: AppHandle,
    request: model::Request,
    events: tauri::ipc::Channel<model::Chunk>,
) -> Result<(), String> {
    let d = app.state::<Desk>();
    let name = window.label().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let (cfg, source) = {
        let mut sessions = d.sessions.lock().unwrap();
        let session = sessions.get_mut(&name).ok_or("浮窗已关闭")?;
        if session.cancel.is_some() {
            return Err("正在回答上一个问题".into());
        }
        session.cancel = Some(cancel.clone());
        (session.config.clone(), session.source.clone())
    };
    let worker = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        model::ask(cfg, source, request, worker, events)
    })
    .await;
    if let Some(s) = d.sessions.lock().unwrap().get_mut(&name) {
        if s.cancel.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
            s.cancel = None
        }
    }
    result.map_err(|_| "请求处理异常")?
}
fn dispatch(app: &AppHandle, msg: &str) {
    match msg {
        // The GNOME media-keys daemon launches our shortcut command.
        // Other X11 desktops deliver key events directly to Keys::listen.
        #[cfg(windows)]
        "--ask" => quick_ask(app),
        #[cfg(target_os = "linux")]
        "--ask" if app.state::<Desk>().keys.uses_gnome() => quick_ask(app),
        #[cfg(target_os = "linux")]
        "--ask" => (),
        "--tray" | "--text" | "--capture" => (),
        "--quit" => app.exit(0),
        _ => settings(app),
    }
}
#[cfg(windows)]
fn main() -> std::process::ExitCode {
    // NSIS probes the staged executable before creating application files,
    // shortcuts or settings. Never open a tray, WebView or CLI in this mode.
    #[cfg(feature = "webview2-bootstrapper")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--ensure-webview2")
    {
        return match win::runtime::ensure() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            win::show_error(&format!("无法启动 Quick Ask。\n{err}"));
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run()
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        || std::env::var_os("DISPLAY").is_none()
    {
        return Err("此原型需要 Linux X11 会话".into());
    }
    let dir = config::dir();
    fs::create_dir_all(&dir)?;
    #[cfg(target_os = "linux")]
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let msg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "--settings".into());
    #[cfg(windows)]
    let Some(control) = win::Control::start(&msg, &dir)?
    else {
        return Ok(());
    };
    #[cfg(target_os = "linux")]
    let (_lock, endpoint, socket) = {
        let lock = fs::File::create(dir.join("app.lock"))?;
        let endpoint = dir.join("control.sock");
        if lock.try_lock().is_err() {
            UnixDatagram::unbound()?.send_to(msg.as_bytes(), endpoint)?;
            return Ok(());
        }
        if msg == "--quit" {
            return Ok(());
        }
        let _ = fs::remove_file(&endpoint);
        let socket = UnixDatagram::bind(&endpoint)?;
        (lock, endpoint, socket)
    };
    // Only the primary process can repair WebView2, before Tauri starts.
    #[cfg(all(windows, feature = "webview2-bootstrapper"))]
    win::runtime::ensure()?;
    let keys = Keys::new()?;
    let config = Config::load();
    let error = keys.set(&config).err().unwrap_or_default();
    let desk = Desk {
        config: Mutex::new(config),
        keys: keys.clone(),
        sessions: Mutex::new(HashMap::new()),
        next: AtomicU64::new(1),
        error: Mutex::new(error),
        ask_item: Mutex::new(None),
    };
    let app = tauri::Builder::default()
        .manage(desk)
        .manage(Arc::new(browser_login::Pending::default()))
        .invoke_handler(tauri::generate_handler![
            boot,
            save,
            compatible_models,
            browser_login,
            cancel_browser_login,
            relay_login,
            relay_logout,
            relay_models,
            open_wallet,
            grow,
            ask,
            stop,
            nested,
            preferences
        ])
        .setup(move |app| {
            let item = |id: &str, t: &str| MenuItem::with_id(app, id, t, true, None::<&str>);
            let ask = MenuItem::with_id(app, "--ask", "快速提问", cfg!(windows), None::<&str>)?;
            let settings_item = item("--settings", "模型与设置…")?;
            let quit = item("--quit", "退出 Quick Ask")?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&ask, &sep, &settings_item, &quit])?;
            let icon = app.default_window_icon().unwrap().clone();
            TrayIconBuilder::new()
                .icon(icon)
                .tooltip("Quick Ask")
                .menu(&menu)
                .on_menu_event(|a, event| {
                    let cmd = event.id().as_ref().to_owned();
                    let handle = a.clone();
                    #[cfg(windows)]
                    deferred(move || {
                        thread::sleep(Duration::from_millis(100));
                        dispatch(&handle, &cmd)
                    });
                    #[cfg(target_os = "linux")]
                    glib::timeout_add_once(Duration::from_millis(180), move || {
                        dispatch(&handle, &cmd)
                    });
                })
                .build(app)?;
            let d = app.state::<Desk>();
            *d.ask_item.lock().unwrap() = Some(ask);
            refresh(&d, &d.config.lock().unwrap());
            let handle = app.handle().clone();
            keys.listen(handle.clone());
            #[cfg(windows)]
            control.listen(handle.clone());
            let first = if d.error.lock().unwrap().is_empty() {
                msg
            } else {
                "--settings".into()
            };
            let h = handle.clone();
            deferred(move || dispatch(&h, &first));
            #[cfg(target_os = "linux")]
            thread::spawn(move || {
                let mut buf = [0; 32];
                while let Ok(n) = socket.recv(&mut buf) {
                    let cmd = String::from_utf8_lossy(&buf[..n]).to_string();
                    let a = handle.clone();
                    deferred(move || dispatch(&a, &cmd));
                }
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::Destroyed = e {
                if w.label() == "settings" {
                    w.state::<Arc<browser_login::Pending>>().cancel();
                }
                if let Some(session) = w.state::<Desk>().sessions.lock().unwrap().remove(w.label())
                {
                    if let Some(c) = session.cancel {
                        c.store(true, Ordering::Relaxed)
                    }
                }
            }
        })
        .build(tauri::generate_context!())?;
    app.run(move |a, event| match event {
        tauri::RunEvent::ExitRequested {
            api, code: None, ..
        } => api.prevent_exit(),
        tauri::RunEvent::Exit => {
            for session in a.state::<Desk>().sessions.lock().unwrap().values() {
                if let Some(c) = &session.cancel {
                    c.store(true, Ordering::Relaxed)
                }
            }
            a.state::<Desk>().keys.cleanup();
            #[cfg(target_os = "linux")]
            let _ = fs::remove_file(&endpoint);
        }
        _ => (),
    });
    Ok(())
}
