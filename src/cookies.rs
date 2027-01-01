//! Cookies: read them from a Firefox profile, keep a persistent jar for our
//! own sessions (usercode_auth, op_* cookies, firewall cookies), and answer
//! `Cookie:` headers for a request URL.

use serde::{Deserialize, Serialize};
use std::path::Path;

fn host_matches(cookie_host: &str, host: &str) -> bool {
    let ch = cookie_host.trim_start_matches('.');
    host == ch || host.ends_with(&format!(".{}", ch))
}

/// Returns "name=value" pairs for every non-expired cookie applicable to `host`.
/// Never fails hard: on any error an empty list is returned.
pub fn load(profile_dir: &str, host: &str) -> Vec<(String, String)> {
    if profile_dir.trim().is_empty() {
        return vec![];
    }
    let db = Path::new(profile_dir).join("cookies.sqlite");
    if !db.exists() {
        return vec![];
    }
    // Copy db (+wal) to a temp dir: Firefox keeps the file locked/WAL.
    // Unique per call: several image/thread workers load cookies concurrently.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmpdir = std::env::temp_dir().join(format!("chud-ck-{}-{}", std::process::id(), seq));
    let _ = std::fs::create_dir_all(&tmpdir);
    let tmpdb = tmpdir.join("cookies.sqlite");
    if std::fs::copy(&db, &tmpdb).is_err() {
        return vec![];
    }
    for suffix in ["-wal", "-shm"] {
        let src = Path::new(profile_dir).join(format!("cookies.sqlite{}", suffix));
        if src.exists() {
            let _ = std::fs::copy(&src, tmpdir.join(format!("cookies.sqlite{}", suffix)));
        }
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let mut out = Vec::new();
    if let Ok(conn) = rusqlite::Connection::open(&tmpdb) {
        let mut stmt = conn
            .prepare("SELECT host, name, value, expiry FROM moz_cookies")
            .ok();
        if let Some(stmt) = stmt.as_mut() {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            }) {
                for (ch, name, value, expiry) in rows.flatten() {
                    if expiry != 0 && expiry < now_ms {
                        continue;
                    }
                    if host_matches(&ch, host) {
                        out.push((name, value));
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmpdir);
    out
}

/// One cookie stored by chud. `expires` is a unix timestamp in milliseconds;
/// `persist` is false for cookies copied from Firefox (we only write cookies
/// received from the site into our own jar file).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cookie {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub secure: bool,
    #[serde(default)]
    pub expires: Option<i64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub persist: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Jar {
    #[serde(default)]
    pub cookies: Vec<Cookie>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Split a URL into (host, path, is_https). Handles URLs without a scheme too.
fn split_url(url: &str) -> (&str, &str, bool) {
    let (scheme, rest) = match url.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => ("https".to_string(), url),
    };
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split('?').next().unwrap_or(host);
    let host = host.split('#').next().unwrap_or(host);
    let path = match rest.find('/') {
        Some(i) => {
            let p = &rest[i..];
            p.split('?').next().unwrap_or(p)
        }
        None => "/",
    };
    let host = host.split(':').next().unwrap_or(host);
    (
        host,
        if path.is_empty() { "/" } else { path },
        scheme == "https",
    )
}

fn default_cookie_path(req_path: &str) -> String {
    if !req_path.starts_with('/') {
        return "/".into();
    }
    match req_path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => req_path[..i].to_string(),
    }
}

fn path_matches(cookie_path: &str, req_path: &str) -> bool {
    if cookie_path.is_empty() || cookie_path == "/" {
        return true;
    }
    if !req_path.starts_with(cookie_path) {
        return false;
    }
    matches!(
        req_path.as_bytes().get(cookie_path.len()),
        None | Some(b'/')
    )
}

fn parse_month(m: &str) -> Option<u32> {
    let m = m.to_ascii_lowercase();
    for (i, name) in [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .enumerate()
    {
        if m.starts_with(name) {
            return Some(i as u32 + 1);
        }
    }
    None
}

/// Days since 1970-01-01 from a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Parse an RFC 1123 date like `Wed, 21 Oct 2015 07:28:00 GMT` into unix ms.
fn parse_http_date_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let rest = match s.find(',') {
        Some(i) => s[i + 1..].trim(),
        None => s,
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: i64 = parts[0].parse().ok()?;
    let month = parse_month(parts[1])? as i64;
    let year: i64 = parts[2].parse().ok()?;
    let hms: Vec<&str> = parts[3].split(':').collect();
    if hms.len() != 3 {
        return None;
    }
    let hour: i64 = hms[0].parse().ok()?;
    let min: i64 = hms[1].parse().ok()?;
    let sec: i64 = hms[2].parse().ok()?;
    let days = days_from_civil(year, month, day);
    Some((days * 86400 + hour * 3600 + min * 60 + sec) * 1000)
}

fn parse_set_cookie(host: &str, req_path: &str, header_value: &str, now: i64) -> Option<Cookie> {
    let mut parts = header_value.split(';');
    let first = parts.next()?.trim();
    let (name, value) = first.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut c = Cookie {
        domain: host.to_ascii_lowercase(),
        path: default_cookie_path(req_path),
        name: name.to_string(),
        value: value.trim().to_string(),
        secure: false,
        expires: None,
        persist: true,
    };
    let mut expired = false;
    for attr in parts {
        let attr = attr.trim();
        let (k, v) = match attr.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()),
            None => (attr.trim().to_ascii_lowercase(), String::new()),
        };
        match k.as_str() {
            "domain" => {
                let d = v.trim_start_matches('.').to_ascii_lowercase();
                if !d.is_empty() && host_matches(&d, host) {
                    c.domain = d;
                }
            }
            "path" => {
                if v.starts_with('/') {
                    c.path = v;
                }
            }
            "secure" => c.secure = true,
            "max-age" => {
                if let Ok(secs) = v.parse::<i64>() {
                    if secs <= 0 {
                        expired = true;
                    } else {
                        c.expires = Some(now.saturating_add(secs.saturating_mul(1000)));
                    }
                }
            }
            "expires" => {
                if let Some(ts) = parse_http_date_ms(&v) {
                    if ts <= now {
                        expired = true;
                    }
                    c.expires = Some(ts);
                }
            }
            _ => {}
        }
    }
    if expired {
        c.expires = Some(0);
    }
    Some(c)
}

impl Jar {
    pub fn load(path: &Path) -> Jar {
        let mut jar: Jar = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        for c in &mut jar.cookies {
            c.persist = true;
        }
        jar
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let stored = Jar {
            cookies: self.cookies.iter().filter(|c| c.persist).cloned().collect(),
        };
        if let Ok(s) = serde_json::to_string_pretty(&stored) {
            let _ = crate::config::atomic_write(path, s.as_bytes());
        }
    }

    /// Add cookies read from Firefox as a non-persisted fallback layer.
    pub fn seed_firefox(&mut self, host: &str, pairs: &[(String, String)]) {
        let host = host.to_ascii_lowercase();
        if host.is_empty() {
            return;
        }
        for (name, value) in pairs {
            // Our own jar entry (if any) wins over the browser's stale copy.
            if self
                .cookies
                .iter()
                .any(|c| c.name == *name && host_matches(&c.domain, &host))
            {
                continue;
            }
            self.cookies.push(Cookie {
                domain: host.clone(),
                path: "/".into(),
                name: name.clone(),
                value: value.clone(),
                secure: false,
                expires: None,
                persist: false,
            });
        }
    }

    #[cfg(test)]
    pub fn has_cookie(&self, host: &str, name: &str) -> bool {
        let host = host.to_ascii_lowercase();
        self.cookies
            .iter()
            .any(|c| c.name == name && host_matches(&c.domain, &host))
    }

    /// Store a `Set-Cookie` header from a response to `url`.
    pub fn store_set_cookie(&mut self, url: &str, header_value: &str) {
        let (host, path, _) = split_url(url);
        let now = now_ms();
        let Some(c) = parse_set_cookie(host, path, header_value, now) else {
            return;
        };
        let gone = c.expires.map(|e| e <= now).unwrap_or(false);
        self.cookies.retain(|old| {
            !(old.name == c.name
                && old.domain.eq_ignore_ascii_case(&c.domain)
                && old.path == c.path)
        });
        if !gone {
            self.cookies.push(c);
        }
    }

    /// Build the `Cookie:` header value for a request URL.
    pub fn header_for(&self, url: &str) -> Option<String> {
        let (host, req_path, https) = split_url(url);
        let host = host.to_ascii_lowercase();
        let now = now_ms();
        let mut seen = std::collections::HashSet::new();
        let mut pairs: Vec<String> = Vec::new();
        // send longer paths first, so a more specific cookie wins the name
        let mut matching: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| {
                if c.expires.map(|e| e <= now).unwrap_or(false) {
                    return false;
                }
                if c.secure && !https {
                    return false;
                }
                host_matches(&c.domain, &host) && path_matches(&c.path, req_path)
            })
            .collect();
        matching.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        for c in matching {
            if seen.insert(c.name.clone()) {
                pairs.push(format!("{}={}", c.name, c.value));
            }
        }
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_cookie_roundtrip_and_domain_matching() {
        let mut jar = Jar::default();
        jar.store_set_cookie(
            "https://2ch.su/test/res/263598.html",
            "usercode_auth=abc123; Path=/; Domain=.2ch.su; Max-Age=3600; Secure; HttpOnly",
        );
        assert!(jar.has_cookie("2ch.su", "usercode_auth"));
        assert!(jar.has_cookie("sub.2ch.su", "usercode_auth"));
        assert!(!jar.has_cookie("2ch.org", "usercode_auth"));
        let h = jar.header_for("https://2ch.su/user/posting?nc=1").unwrap();
        assert_eq!(h, "usercode_auth=abc123");
        assert!(jar.header_for("http://2ch.su/").is_none());
        jar.store_set_cookie("https://2ch.su/", "usercode_auth=gone; Path=/; Max-Age=0");
        assert!(!jar.has_cookie("2ch.su", "usercode_auth"));
    }

    #[test]
    fn persistent_jar_survives_reload() {
        let base = std::env::temp_dir().join(format!("chud-jar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let path = base.join("cookies.json");
        let mut jar = Jar::default();
        jar.store_set_cookie("https://2ch.su/", "op_test_1=42; Path=/; Max-Age=100");
        jar.seed_firefox("2ch.su", &[("from_browser".into(), "x".into())]);
        jar.save(&path);
        let loaded = Jar::load(&path);
        assert!(loaded.has_cookie("2ch.su", "op_test_1"));
        assert!(!loaded.has_cookie("2ch.su", "from_browser"));
        assert!(loaded
            .header_for("https://2ch.su/")
            .unwrap()
            .contains("op_test_1=42"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
