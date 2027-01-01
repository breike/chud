//! Read cookies for a host from a Firefox profile's cookies.sqlite.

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

pub fn header(pairs: &[(String, String)]) -> Option<String> {
    if pairs.is_empty() {
        None
    } else {
        Some(
            pairs
                .iter()
                .map(|(n, v)| format!("{}={}", n, v))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }
}
