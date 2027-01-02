// A loopback redirect carries only a short-lived code. The verifier stays in Rust.
use crate::new_api;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Pending(Mutex<Option<Arc<()>>>);

impl Pending {
    pub fn cancel(&self) {
        self.0.lock().unwrap().take();
    }

    fn active(&self, id: &Arc<()>) -> bool {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|v| Arc::ptr_eq(v, id))
    }

    pub async fn login(self: &Arc<Self>) -> Result<new_api::Profile, String> {
        let id = Arc::new(());
        {
            let mut slot = self.0.lock().unwrap();
            if slot.is_some() {
                return Err("已有登录请求，请先取消".into());
            }
            *slot = Some(id.clone());
        }
        let pending = self.clone();
        let ticket = id.clone();
        let callback = tauri::async_runtime::spawn_blocking(move || wait(&pending, &ticket))
            .await
            .map_err(|_| "无法启动浏览器登录".to_string())
            .and_then(|v| v);
        let mut browser = None;
        let result = match callback {
            Ok((stream, code, verifier)) => {
                browser = Some(stream);
                if self.active(&id) {
                    new_api::exchange(code, verifier).await
                } else {
                    Err("已取消登录".into())
                }
            }
            Err(e) => Err(e),
        };
        let result = {
            let mut slot = self.0.lock().unwrap();
            if slot.as_ref().is_some_and(|v| Arc::ptr_eq(v, &id)) {
                *slot = None;
                result.and_then(new_api::save_account)
            } else {
                Err("已取消登录".into())
            }
        };
        if let Some(mut stream) = browser {
            respond(
                &mut stream,
                if result.is_ok() {
                    "登录成功"
                } else {
                    "未完成登录"
                },
            );
        }
        result
    }
}

fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "无法生成登录请求")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn wait(pending: &Pending, id: &Arc<()>) -> Result<(TcpStream, String, String), String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "无法监听本机登录回调")?;
    let port = listener
        .local_addr()
        .map_err(|_| "无法获取回调地址")?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|_| "无法启动登录服务")?;
    let verifier = random()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random()?;
    #[cfg(windows)]
    if !crate::win::open_url(&format!(
        "https://quickask.app/#desktop={port}.{state}.{challenge}"
    )) {
        return Err("无法打开默认浏览器".into());
    }
    #[cfg(target_os = "linux")]
    let rx = {
        let mut child = std::process::Command::new("xdg-open")
            .arg(format!(
                "https://quickask.app/#desktop={port}.{state}.{challenge}"
            ))
            .spawn()
            .map_err(|_| "无法打开默认浏览器")?;
        // Some xdg-open implementations wait for the entire browser process to exit.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait().is_ok_and(|s| s.success()));
        });
        rx
    };
    let deadline = Instant::now() + Duration::from_secs(300);
    while pending.active(id) {
        #[cfg(target_os = "linux")]
        if matches!(rx.try_recv(), Ok(false)) {
            return Err("无法打开默认浏览器".into());
        }
        if Instant::now() >= deadline {
            return Err("网页登录已超时，请重试".into());
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(75));
                continue;
            }
            Err(_) => return Err("无法接收登录回调".into()),
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(700)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
        let mut reader = BufReader::new((&stream).take(8192));
        let mut request = String::new();
        let start = Instant::now();
        while !request.ends_with("\r\n\r\n") && start.elapsed() < Duration::from_secs(1) {
            if !matches!(reader.read_line(&mut request), Ok(n) if n > 0) {
                break;
            }
        }
        match parse(&request, port, &state) {
            Some("cancel") => {
                respond(&mut stream, "已取消登录");
                return Err("已取消登录".into());
            }
            Some(code) => return Ok((stream, code.to_owned(), verifier)),
            None => {
                let _ = stream.write_all(
                    b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                );
            }
        }
    }
    Err("已取消登录".into())
}

fn parse<'a>(request: &'a str, port: u16, state: &str) -> Option<&'a str> {
    if !request.ends_with("\r\n\r\n") {
        return None;
    }
    let mut lines = request.lines();
    let target = lines
        .next()?
        .strip_prefix("GET /callback?state=")?
        .strip_suffix(" HTTP/1.1")?;
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    });
    if hosts.next()? != format!("127.0.0.1:{port}") || hosts.next().is_some() {
        return None;
    }
    let result = target.strip_prefix(state)?;
    if result == "&error=cancelled" {
        return Some("cancel");
    }
    let code = result.strip_prefix("&code=")?;
    (code.len() == 43
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(code)
}

fn respond(stream: &mut TcpStream, title: &str) {
    let html = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>{title} · Quick Ask</title>
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#111614;color:#eef7f2;font:16px system-ui;text-align:center}}
main{{padding:40px;border:1px solid #34423d;border-radius:22px;background:#1b2320}}b{{color:#77e6c1}}p{{color:#aabbb2;margin:0}}</style>
<main><b>Quick Ask</b><h1>{title}</h1><p>可以关闭此标签页，返回桌面客户端。</p></main></html>"#
    );
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{html}", html.len());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_expected_callback() {
        let code = random().unwrap();
        let req = format!(
            "GET /callback?state=abc&code={code} HTTP/1.1\r\nHost: 127.0.0.1:12345\r\n\r\n"
        );
        assert_eq!(parse(&req, 12345, "abc"), Some(code.as_str()));
        assert_eq!(parse(&req, 12345, "xyz"), None);
        assert_eq!(parse(&req, 12346, "abc"), None);
        assert_eq!(parse(&req.replace("GET", "POST"), 12345, "abc"), None);
        assert_eq!(parse(&req.replace(&code, "invalid"), 12345, "abc"), None);
        assert_eq!(
            parse(
                &req.replace(&format!("code={code}"), "error=cancelled"),
                12345,
                "abc"
            ),
            Some("cancel")
        );
    }
}
