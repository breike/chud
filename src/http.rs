//! Tiny blocking HTTP client over ureq with optional SOCKS5 proxy, a cookie
//! jar (seeded from Firefox and persisted for our own sessions), retries.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ureq::unversioned::multipart::Form;

use crate::cookies::Jar;

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    jar: Arc<Mutex<Jar>>,
    jar_path: Option<PathBuf>,
    pub had_cookie: bool,
}

impl Client {
    pub fn new(proxy: Option<&str>, ua: &str, jar: Jar, jar_path: Option<PathBuf>) -> Client {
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
        let had_cookie = !jar.cookies.is_empty();
        Client {
            agent: b.build().new_agent(),
            jar: Arc::new(Mutex::new(jar)),
            jar_path,
            had_cookie,
        }
    }

    fn lock_jar(&self) -> std::sync::MutexGuard<'_, Jar> {
        self.jar.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cookie_for(&self, url: &str) -> Option<String> {
        self.lock_jar().header_for(url)
    }

    fn absorb_cookies(&self, url: &str, values: &[String]) {
        if values.is_empty() {
            return;
        }
        {
            let mut jar = self.lock_jar();
            for v in values {
                jar.store_set_cookie(url, v);
            }
            if let Some(path) = &self.jar_path {
                jar.save(path);
            }
        }
    }

    fn debug(&self) -> bool {
        std::env::var("CHUD_DEBUG").is_ok()
    }

    fn read_response(
        &self,
        url: &str,
        resp: ureq::http::Response<ureq::Body>,
    ) -> Result<(u16, Vec<u8>), String> {
        let (status, body, _) = self.read_response_parts(url, resp)?;
        Ok((status, body))
    }

    fn read_response_parts(
        &self,
        url: &str,
        mut resp: ureq::http::Response<ureq::Body>,
    ) -> Result<(u16, Vec<u8>, Option<String>), String> {
        let status = resp.status().as_u16();
        let location = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let set_cookies: Vec<String> = resp
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(|s| s.to_string())
            .collect();
        if self.debug() {
            eprintln!("[http] status {} {}", status, url);
        }
        let body = resp
            .body_mut()
            .with_config()
            .limit(32 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        self.absorb_cookies(url, &set_cookies);
        if self.debug() {
            eprintln!("[http] body {} bytes", body.len());
        }
        Ok((status, body, location))
    }

    fn get_once(&self, url: &str, want_bytes: bool) -> Result<(u16, Vec<u8>), String> {
        let mut req = self.agent.get(url);
        let cookie = self.cookie_for(url);
        if let Some(c) = &cookie {
            req = req.header("Cookie", c.as_str());
        }
        if self.debug() {
            eprintln!("[http] GET {} cookie={}", url, cookie.is_some());
        }
        let resp = req.call().map_err(|e| e.to_string())?;
        let _ = want_bytes;
        self.read_response(url, resp)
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

    /// POST a JSON body once (no retry: posting/captcha requests are stateful).
    pub fn post_json(&self, url: &str, body: &str) -> Result<(u16, Vec<u8>), String> {
        let mut req = self
            .agent
            .post(url)
            .header("Content-Type", "application/json; charset=utf-8")
            .header("Accept", "application/json, text/javascript, */*; q=0.01")
            .header("X-Requested-With", "XMLHttpRequest");
        let cookie = self.cookie_for(url);
        if let Some(c) = &cookie {
            req = req.header("Cookie", c.as_str());
        }
        if self.debug() {
            eprintln!("[http] POST json {} cookie={}", url, cookie.is_some());
        }
        let resp = req.send(body.as_bytes()).map_err(|e| e.to_string())?;
        self.read_response(url, resp)
    }

    /// POST a multipart/form-data form once. Text fields keep their order;
    /// every file is attached under `file_field` with its own filename/MIME.
    pub fn post_multipart(
        &self,
        url: &str,
        fields: &[(String, String)],
        file_field: &str,
        files: &[PathBuf],
        extra_headers: &[(&str, &str)],
    ) -> Result<(u16, Vec<u8>), String> {
        let named: Vec<(String, PathBuf)> = files
            .iter()
            .map(|p| (file_field.to_string(), p.clone()))
            .collect();
        let (status, body, _) =
            self.post_multipart_named(url, fields, &named, extra_headers, true)?;
        Ok((status, body))
    }

    /// Multipart POST where each file can have its own field name (vichan uses
    /// `file1`, `file2`, …). When `follow_redirects` is false the raw 3xx
    /// response is returned together with its `Location` header (ureq drops
    /// fragments from followed redirects, but vichan puts the new post number
    /// in the fragment).
    pub fn post_multipart_named(
        &self,
        url: &str,
        fields: &[(String, String)],
        files: &[(String, PathBuf)],
        extra_headers: &[(&str, &str)],
        follow_redirects: bool,
    ) -> Result<(u16, Vec<u8>, Option<String>), String> {
        let mut form = Form::new();
        for (k, v) in fields {
            form = form.text(k.as_str(), v.as_str());
        }
        for (field, path) in files {
            let part = ureq::unversioned::multipart::Part::file(path)
                .map_err(|e| format!("{}: {}", path.display(), e))?;
            form = form.part(field.as_str(), part);
        }
        let mut req = self.agent.post(url);
        let cookie = self.cookie_for(url);
        if let Some(c) = &cookie {
            req = req.header("Cookie", c.as_str());
        }
        for (k, v) in extra_headers {
            req = req.header(*k, *v);
        }
        if !follow_redirects {
            req = req.config().max_redirects(0).build();
        }
        if self.debug() {
            eprintln!("[http] POST multipart {} cookie={}", url, cookie.is_some());
        }
        let resp = req.send(form).map_err(|e| e.to_string())?;
        self.read_response_parts(url, resp)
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
            let cookie = self.cookie_for(url);
            if let Some(c) = &cookie {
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
            let set_cookies: Vec<String> = resp
                .headers()
                .get_all("set-cookie")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .map(|s| s.to_string())
                .collect();
            if status != 200 {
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
            self.absorb_cookies(url, &set_cookies);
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
