mod badge;
mod capture;
mod config;
mod gnome;
mod hotkeys;
mod model;
mod visual;
use config::Config;
use gtk::{gdk, glib};
use hotkeys::Keys;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    os::unix::{fs::PermissionsExt, net::UnixDatagram},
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
    passive: bool,
}
struct Desk {
    config: Mutex<Config>,
    keys: Arc<Keys>,
    sessions: Mutex<HashMap<String, Session>>,
    epoch: AtomicU64,
    next: AtomicU64,
    error: Mutex<String>,
    menu: Mutex<Option<[MenuItem<tauri::Wry>; 2]>>,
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
        .on_navigation(|u| u.host_str() == Some("localhost"))
        .build();
    if let Err(e) = r {
        eprintln!("设置窗口无法打开：{e}")
    }
}
fn notice(app: &AppHandle, msg: &str) {
    *app.state::<Desk>().error.lock().unwrap() = msg.to_owned();
    settings(app)
}
fn close_passive(app: &AppHandle) {
    let d = app.state::<Desk>();
    let old: Vec<_> = d
        .sessions
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, s)| s.passive)
        .map(|(k, _)| k.clone())
        .collect();
    for key in old {
        if let Some(w) = app.get_webview_window(&key) {
            let _ = w.close();
        }
    }
}
// Keep the gap between the controls transparent and click-through on X11,
// including on desktops without a compositing window manager.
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
fn panel(app: &AppHandle, source: Source, point: (i32, i32), passive: bool) {
    close_passive(app);
    let d = app.state::<Desk>();
    if d.sessions.lock().unwrap().len() >= 10 {
        notice(app, "已有 10 个问答窗口，请先关闭一部分");
        return;
    }
    let key = format!("ask-{}", d.next.fetch_add(1, Ordering::Relaxed));
    let area = capture::room(point);
    let (w, h) = (324, 84);
    let x = (point.0 + 16)
        .min(area.x() + area.width() - w - 8)
        .max(area.x());
    let y = if point.1 + 18 + h < area.y() + area.height() {
        point.1 + 16
    } else {
        (point.1 - h - 12).max(area.y())
    };
    // Keep the recipient fixed for the life of a panel, even if settings change.
    let config = d.config.lock().unwrap().clone();
    d.sessions.lock().unwrap().insert(
        key.clone(),
        Session {
            config,
            source,
            cancel: None,
            passive,
        },
    );
    let build = WebviewWindowBuilder::new(app, &key, WebviewUrl::default())
        .title("Quick Ask")
        .decorations(false)
        .visible(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(!passive)
        .inner_size(w as f64, h as f64)
        .transparent(true)
        .min_inner_size(324., 84.)
        .position(x as f64, y as f64)
        .on_navigation(|u| u.host_str() == Some("localhost"))
        .build();
    if let Err(e) = build {
        d.sessions.lock().unwrap().remove(&key);
        eprintln!("浮窗创建失败：{e}");
        return;
    }
    if let Ok(native) = build.unwrap().gtk_window() {
        use gtk::prelude::WidgetExt;
        if passive {
            gtk::prelude::GtkWindowExt::set_focus_on_map(&native, false);
        } else {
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
        }
        frame_shape(&native, w, h);
        let size = std::cell::Cell::new((w, h));
        native.connect_size_allocate(move |win, alloc| {
            let next = (alloc.width(), alloc.height());
            if size.replace(next) != next {
                frame_shape(win, next.0, next.1);
            }
        });
    }
    if passive {
        let handle = app.clone();
        glib::timeout_add_local_once(Duration::from_secs(8), move || {
            let auto = handle
                .state::<Desk>()
                .sessions
                .lock()
                .unwrap()
                .get(&key)
                .is_some_and(|s| s.passive);
            if auto {
                if let Some(w) = handle.get_webview_window(&key) {
                    let _ = w.close();
                }
            }
        });
    }
}
fn trigger(app: &AppHandle, force: bool, passive: bool) {
    if !force && !passive {
        let a = app.clone();
        glib::idle_add_once(move || {
            if capture::busy() {
                return;
            }
            close_passive(&a);
            let context = a.state::<Desk>().config.lock().unwrap().context;
            capture::pick(a, context);
        });
        return;
    }
    text_or_capture(app, force, passive)
}
fn text_or_capture(app: &AppHandle, force: bool, passive: bool) {
    let a = app.clone();
    glib::idle_add_once(move || {
        let desk = a.state::<Desk>();
        if capture::busy() {
            return;
        }
        let active = desk.keys.active();
        if passive && (active.pid == std::process::id() || !active.primary) {
            return;
        }
        let context = desk.config.lock().unwrap().context;
        if force || !active.primary {
            if !passive {
                capture::show(a.clone(), active, context)
            }
            return;
        }
        let point = capture::pointer();
        let pid = active.pid;
        let epoch = desk.epoch.load(Ordering::Relaxed);
        let done = std::rc::Rc::new(std::cell::Cell::new(false));
        let fallback = done.clone();
        let backup = a.clone();
        let from = active.clone();
        glib::timeout_add_local_once(Duration::from_millis(650), move || {
            if !fallback.replace(true) && !passive {
                capture::show(backup, from, context)
            }
        });
        gtk::Clipboard::get(&gdk::SELECTION_PRIMARY).request_text(move |_, txt| {
            if done.replace(true) {
                return;
            }
            let text: String = txt.unwrap_or("").trim().chars().take(12000).collect();
            if text.is_empty() {
                if !passive {
                    capture::show(a, active, context)
                }
                return;
            }
            let name = if active.class.is_empty() {
                "已选文字".into()
            } else {
                active.class
            };
            thread::spawn(move || {
                let ctx = if context {
                    capture::nearby(pid, &text, point).unwrap_or_default()
                } else {
                    String::new()
                };
                glib::idle_add_once(move || {
                    if passive && epoch != a.state::<Desk>().epoch.load(Ordering::Relaxed) {
                        return;
                    }
                    panel(
                        &a,
                        Source {
                            text,
                            context: ctx,
                            name,
                            ..Source::default()
                        },
                        point,
                        passive,
                    )
                });
            });
        });
    });
}
fn refresh(d: &Desk, c: &Config) {
    if let Some(menu) = d.menu.lock().unwrap().as_ref() {
        let _ = menu[0].set_text(format!("点选提问    {}", c.ask_key));
        let _ = menu[1].set_text(format!("截图提问    {}", c.capture_key));
    }
}
#[derive(Serialize)]
struct Boot {
    config: Option<Config>,
    source: Option<Source>,
    provider: String,
    error: String,
    passive: bool,
}
#[tauri::command]
fn boot(window: Window, desk: tauri::State<'_, Desk>) -> Boot {
    let cfg = desk.config.lock().unwrap().clone();
    let list = desk.sessions.lock().unwrap();
    let s = list.get(window.label());
    let current = s.map(|s| &s.config).unwrap_or(&cfg);
    let provider = if current.provider == "codex" {
        "Codex CLI".into()
    } else {
        current.model.clone()
    };
    Boot {
        config: (window.label() == "settings").then_some(cfg),
        source: s.map(|s| s.source.clone()),
        provider,
        error: desk.error.lock().unwrap().clone(),
        passive: s.is_some_and(|s| s.passive),
    }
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
fn activate(window: Window, desk: tauri::State<'_, Desk>) {
    if let Some(s) = desk.sessions.lock().unwrap().get_mut(window.label()) {
        s.passive = false
    }
}
#[tauri::command]
fn grow(window: Window, height: i32, chat: bool, compact: bool) -> Result<(), String> {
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
    glib::idle_add_once(move || panel(&app, source, capture::pointer(), false));
}
#[tauri::command]
fn preferences(app: AppHandle) {
    glib::idle_add_once(move || settings(&app));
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
        session.passive = false;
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
        "--tray" => (),
        "--ask" => trigger(app, false, false),
        "--capture" => trigger(app, true, false),
        "--text" => text_or_capture(app, false, false),
        "--quit" => app.exit(0),
        _ => settings(app),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        || std::env::var_os("DISPLAY").is_none()
    {
        return Err("此原型需要 Linux X11 会话".into());
    }
    let dir = config::dir();
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let msg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "--settings".into());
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
    let keys = Keys::new()?;
    let config = Config::load();
    let error = keys.set(&config).err().unwrap_or_default();
    let desk = Desk {
        config: Mutex::new(config),
        keys: keys.clone(),
        sessions: Mutex::new(HashMap::new()),
        epoch: AtomicU64::new(0),
        next: AtomicU64::new(1),
        error: Mutex::new(error),
        menu: Mutex::new(None),
    };
    let app = tauri::Builder::default()
        .manage(desk)
        .invoke_handler(tauri::generate_handler![
            boot,
            save,
            grow,
            ask,
            stop,
            activate,
            nested,
            preferences
        ])
        .setup(move |app| {
            let item = |id: &str, t: &str| MenuItem::with_id(app, id, t, true, None::<&str>);
            let ask = item("--ask", "点选提问")?;
            let cap = item("--capture", "截图提问")?;
            let text = item("--text", "使用已选文字")?;
            let settings_item = item("--settings", "模型与设置…")?;
            let quit = item("--quit", "退出 Quick Ask")?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&ask, &cap, &text, &sep, &settings_item, &quit])?;
            let icon = app.default_window_icon().unwrap().clone();
            TrayIconBuilder::new()
                .icon(icon)
                .tooltip("Quick Ask")
                .menu(&menu)
                .on_menu_event(|a, event| {
                    let cmd = event.id().as_ref().to_owned();
                    let handle = a.clone();
                    glib::timeout_add_once(Duration::from_millis(180), move || {
                        dispatch(&handle, &cmd)
                    });
                })
                .build(app)?;
            let d = app.state::<Desk>();
            *d.menu.lock().unwrap() = Some([ask, cap]);
            refresh(&d, &d.config.lock().unwrap());
            let handle = app.handle().clone();
            keys.listen(handle.clone());
            let first = if d.error.lock().unwrap().is_empty() {
                msg
            } else {
                "--settings".into()
            };
            let h = handle.clone();
            glib::idle_add_once(move || dispatch(&h, &first));
            thread::spawn(move || {
                let mut buf = [0; 32];
                while let Ok(n) = socket.recv(&mut buf) {
                    let cmd = String::from_utf8_lossy(&buf[..n]).to_string();
                    let a = handle.clone();
                    glib::idle_add_once(move || dispatch(&a, &cmd));
                }
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::Destroyed = e {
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
            let _ = fs::remove_file(&endpoint);
        }
        _ => (),
    });
    Ok(())
}
