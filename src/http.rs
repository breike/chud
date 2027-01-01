//! Tiny blocking HTTP client over ureq with optional SOCKS5 proxy, cookies, retries.

use std::time::Duration;

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    cookie: Option<String>,
    pub had_cookie: bool,
}

impl Client {
    pub fn new(proxy: Option<&str>, ua: &str, cookie: Option<String>) -> Client {
        let mut b = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)));
        if !ua.trim().is_empty() {
            b = b.user_agent(ua);
        }
        if let Some(p) = proxy {
            if !p.trim().is_empty() {
                match ureq::Proxy::new(p) {
                    Ok(proxy) => b = b.proxy(Some(proxy)),
                    Err(e) => eprintln!("bad proxy {:?}: {}", p, e),
                }
            }
        }
        let had_cookie = cookie.is_some();
        Client {
            agent: b.build().new_agent(),
            cookie,
            had_cookie,
        }
    }

    fn get_once(&self, url: &str, want_bytes: bool) -> Result<(u16, Vec<u8>), String> {
        let mut req = self.agent.get(url);
        if let Some(c) = &self.cookie {
            req = req.header("Cookie", c.as_str());
        }
        let dbg = std::env::var("CHUD_DEBUG").is_ok();
        if dbg {
            eprintln!("[http] GET {} cookie={}", url, self.cookie.is_some());
        }
        let mut resp = req.call().map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        if dbg {
            eprintln!("[http] status {} {}", status, url);
        }
        let body = resp
            .body_mut()
            .with_config()
            .limit(32 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        if dbg {
            eprintln!("[http] body {} bytes", body.len());
        }
        let _ = want_bytes;
        Ok((status, body))
    }

    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut last = String::new();
        for (i, delay) in [0u64, 400, 1200, 2500].iter().enumerate() {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(*delay));
            }
            match self.get_once(url, true) {
                Ok((200, body)) => return Ok(body),
                Ok((code, body)) => {
                    let head: String =
                        String::from_utf8_lossy(&body[..body.len().min(80)]).replace('\n', " ");
                    last = format!("HTTP {} from {}: {}", code, url, head);
                    if !matches!(code, 403 | 429 | 500..=599) {
                        break;
                    }
                }
                Err(e) => last = format!("{}: {}", url, e),
            }
        }
        Err(last)
    }

    pub fn get_text(&self, url: &str) -> Result<String, String> {
        self.get(url)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    pub fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        self.get(url)
    }

    /// Stream a (possibly large) file to `dst`, reporting progress as (got, total).
    /// Writes into a `.part` file and renames it into place on success; retries like get().
    pub fn get_to_file(
        &self,
        url: &str,
        dst: &std::path::Path,
        prog: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), String> {
        use std::io::{Read, Write};
        let part = std::path::PathBuf::from(format!("{}.part", dst.display()));
        let mut last = String::new();
        for (i, delay) in [0u64, 400, 1200, 2500].iter().enumerate() {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(*delay));
            }
            let mut req = self.agent.get(url);
            if let Some(c) = &self.cookie {
                req = req.header("Cookie", c.as_str());
            }
            let resp = match req.call() {
                Ok(r) => r,
                Err(e) => {
                    last = format!("{}: {}", url, e);
                    continue;
                }
            };
            let status = resp.status().as_u16();
            if status != 200 {
                let head: String = String::from_utf8_lossy(&[0u8; 0]).into_owned();
                let _ = head;
                last = format!("HTTP {} from {}", status, url);
                if !matches!(status, 403 | 429 | 500..=599) {
                    break;
                }
                continue;
            }
            let total = resp.body().content_length();
            let mut file = match std::fs::File::create(&part) {
                Ok(f) => f,
                Err(e) => return Err(format!("{}: {}", part.display(), e)),
            };
            let mut reader = resp.into_body().into_reader();
            let mut buf = vec![0u8; 64 * 1024];
            let mut got: u64 = 0;
            let mut sent_at = std::time::Instant::now();
            let mut sent: u64 = 0;
            let mut io_err: Option<String> = None;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Err(e) = file.write_all(&buf[..n]) {
                            io_err = Some(e.to_string());
                            break;
                        }
                        got += n as u64;
                        if got - sent >= 256 * 1024 || sent_at.elapsed().as_millis() >= 250 {
                            prog(got, total);
                            sent = got;
                            sent_at = std::time::Instant::now();
                        }
                    }
                    Err(e) => {
                        io_err = Some(e.to_string());
                        break;
                    }
                }
            }
            drop(file);
            if let Some(e) = io_err {
                last = format!("{}: {}", url, e);
                let _ = std::fs::remove_file(&part);
                continue;
            }
            prog(got, total);
            if let Err(e) = std::fs::rename(&part, dst) {
                let _ = std::fs::remove_file(&part);
                return Err(format!("{}: {}", dst.display(), e));
            }
            return Ok(());
        }
        Err(last)
    }
}
