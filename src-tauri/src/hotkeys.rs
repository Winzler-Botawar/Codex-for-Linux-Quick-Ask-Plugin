// A single X connection owns only our two passive grabs. A failed rebind
// preserves the previous shortcuts, including CapsLock/NumLock variants.
use crate::{trigger, Config, Desk};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use x11rb::{
    connection::Connection,
    protocol::{
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{AtomEnum, ConnectionExt, GrabMode, KeyButMask, Window},
        Event,
    },
    rust_connection::RustConnection,
};
type Key = (u16, u8);
const LOCKS: [u16; 4] = [0, 2, 16, 18];

pub struct Keys {
    conn: RustConnection,
    root: Window,
    bindings: Mutex<Vec<Key>>,
    gnome: bool,
}
#[derive(Default, Clone)]
pub struct Active {
    pub pid: u32,
    pub class: String,
    pub primary: bool,
    pub dragging: bool,
}
pub fn parse(s: &str) -> Result<(u16, u32), String> {
    let mut mask = 0;
    let mut key = None;
    for part in s.split('+').map(str::trim) {
        let bit = match part {
            "Win" => 64,
            "Ctrl" => 4,
            "Shift" => 1,
            "Alt" => 8,
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic() && key.is_none() => {
                key = Some(p.as_bytes()[0].to_ascii_lowercase() as u32);
                continue;
            }
            _ => return Err("请使用组合键和一个英文字母".into()),
        };
        if mask & bit != 0 {
            return Err("修饰键重复".into());
        }
        mask |= bit;
    }
    if mask & 76 == 0 || key.is_none() {
        return Err("请加上 Win、Ctrl 或 Alt".into());
    }
    Ok((mask, key.unwrap()))
}
impl Keys {
    pub fn new() -> Result<Arc<Self>, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|_| "无法打开 X11 显示器")?;
        let root = conn.setup().roots[screen].root;
        if conn
            .xfixes_query_version(5, 0)
            .ok()
            .and_then(|r| r.reply().ok())
            .is_some()
        {
            if let Ok(c) = conn.xfixes_select_selection_input(
                root,
                AtomEnum::PRIMARY.into(),
                SelectionEventMask::SET_SELECTION_OWNER,
            ) {
                let _ = c.check();
            }
        }
        Ok(Arc::new(Self {
            conn,
            root,
            bindings: Mutex::new(vec![]),
            gnome: crate::gnome::available(),
        }))
    }
    fn resolve(&self, s: &str) -> Result<Key, String> {
        let (m, sym) = parse(s)?;
        let info = self.conn.setup();
        let lo = info.min_keycode;
        let map = self
            .conn
            .get_keyboard_mapping(lo, info.max_keycode - lo + 1)
            .ok()
            .and_then(|v| v.reply().ok())
            .ok_or("无法读取键盘布局")?;
        let idx = map
            .keysyms
            .chunks(map.keysyms_per_keycode as usize)
            .position(|v| v[0] == sym)
            .ok_or("当前键盘布局中没有此键")?;
        Ok((m, idx as u8 + lo))
    }
    fn release(&self, list: &[Key]) {
        for &(m, k) in list {
            let _ = self.conn.ungrab_key(k, self.root, m.into());
        }
        let _ = self.conn.flush();
    }
    pub fn set(&self, c: &Config) -> Result<(), String> {
        let new = vec![self.resolve(&c.ask_key)?, self.resolve(&c.capture_key)?];
        if new[0] == new[1] {
            return Err("两个快捷键不能相同".into());
        }
        if self.gnome {
            crate::gnome::apply(Some(c))?;
            eprintln!("Quick Ask: GNOME shortcuts enabled");
            return Ok(());
        }
        let mut old = self.bindings.lock().unwrap();
        let mut added = vec![];
        for (i, &(m, k)) in new.iter().enumerate().filter(|(_, key)| !old.contains(key)) {
            for lock in LOCKS {
                if self
                    .conn
                    .grab_key(
                        false,
                        self.root,
                        (m | lock).into(),
                        k,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .ok()
                    .and_then(|v| v.check().ok())
                    .is_none()
                {
                    self.release(&added);
                    let key = if i == 0 { &c.ask_key } else { &c.capture_key };
                    return Err(format!("{key} 已被占用，请换一组快捷键"));
                }
                added.push((m | lock, k));
            }
        }
        for &(m, k) in old.iter().filter(|key| !new.contains(key)) {
            self.release(&LOCKS.map(|b| (m | b, k)));
        }
        *old = new;
        Ok(())
    }
    pub fn cleanup(&self) {
        if self.gnome {
            let _ = crate::gnome::apply(None);
        }
    }
    fn property(&self, w: Window, name: &[u8]) -> Option<Vec<u8>> {
        let atom = self.conn.intern_atom(true, name).ok()?.reply().ok()?.atom;
        if atom == 0 {
            return None;
        }
        self.conn
            .get_property(false, w, atom, AtomEnum::ANY, 0, 256)
            .ok()?
            .reply()
            .ok()
            .map(|v| v.value)
    }
    pub fn app_at_pointer(&self) -> u32 {
        let Some(cursor) = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return 0;
        };
        let mut w = cursor.child;
        // A window manager may reparent the client below its decoration.
        for _ in 0..6 {
            if w == 0 {
                break;
            }
            if let Some(p) = self
                .property(w, b"_NET_WM_PID")
                .and_then(|v| v.get(..4)?.try_into().ok())
                .map(u32::from_ne_bytes)
            {
                return p;
            }
            w = self
                .conn
                .query_pointer(w)
                .ok()
                .and_then(|c| c.reply().ok())
                .map_or(0, |r| r.child);
        }
        0
    }
    pub fn active(&self) -> Active {
        let num = |w, name: &[u8]| {
            self.property(w, name)
                .and_then(|v| v.get(0..4)?.try_into().ok())
                .map(u32::from_ne_bytes)
                .unwrap_or(0)
        };
        let win = num(self.root, b"_NET_ACTIVE_WINDOW");
        let owner = self
            .conn
            .get_selection_owner(AtomEnum::PRIMARY.into())
            .ok()
            .and_then(|r| r.reply().ok())
            .map(|r| r.owner)
            .unwrap_or(0);
        let mask = !self.conn.setup().resource_id_mask;
        let pid = num(win, b"_NET_WM_PID");
        let class = self
            .property(win, b"WM_CLASS")
            .map(|v| {
                String::from_utf8_lossy(&v)
                    .split('\0')
                    .filter(|v| !v.is_empty())
                    .next_back()
                    .unwrap_or("")
                    .chars()
                    .take(70)
                    .collect()
            })
            .unwrap_or_default();
        let dragging = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|r| r.reply().ok())
            .is_some_and(|r| r.mask.contains(KeyButMask::BUTTON1));
        // Ignore a stale PRIMARY owned by a different application.
        let primary = owner != 0
            && win != 0
            && (win & mask == owner & mask || (pid != 0 && num(owner, b"_NET_WM_PID") == pid));
        Active {
            pid,
            class,
            primary,
            dragging,
        }
    }
    pub fn listen(self: Arc<Self>, app: AppHandle) {
        std::thread::spawn(move || {
            let mut last = Instant::now() - Duration::from_secs(1);
            let mut pressed = None;
            while let Ok(event) = self.conn.wait_for_event() {
                match event {
                    Event::KeyPress(e) => {
                        let key = (u16::from(e.state) & (1 | 4 | 8 | 64), e.detail);
                        let action = self.bindings.lock().unwrap().iter().position(|k| *k == key);
                        if let Some(i) = action {
                            if pressed != Some(e.detail)
                                && last.elapsed() > Duration::from_millis(330)
                            {
                                last = Instant::now();
                                trigger(&app, i == 1, false);
                            }
                            pressed = Some(e.detail);
                        }
                    }
                    Event::KeyRelease(_) => pressed = None,
                    Event::XfixesSelectionNotify(e) => {
                        let desk = app.state::<Desk>();
                        let n = desk
                            .epoch
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                            + 1;
                        if !desk.config.lock().unwrap().automatic {
                            continue;
                        }
                        let a = app.clone();
                        gtk::glib::idle_add_once(move || crate::close_passive(&a));
                        if e.owner == 0 {
                            continue;
                        }
                        let a = app.clone();
                        gtk::glib::timeout_add(Duration::from_millis(180), move || {
                            let d = a.state::<Desk>();
                            if d.epoch.load(std::sync::atomic::Ordering::Relaxed) == n
                                && d.config.lock().unwrap().automatic
                            {
                                if d.keys.active().dragging {
                                    return gtk::glib::ControlFlow::Continue;
                                }
                                trigger(&a, false, true);
                            }
                            gtk::glib::ControlFlow::Break
                        });
                    }
                    _ => (),
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate() {
        assert_eq!(parse("Shift+Win+Q"), Ok((65, 113)));
        for s in ["Q", "Shift+Q", "Ctrl+Ctrl+Q", "Win+Q+A"] {
            assert!(parse(s).is_err())
        }
    }
}
