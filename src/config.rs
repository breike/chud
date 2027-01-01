//! Settings: proxy, Firefox profile (cookies), theme, site instances.
//!
//! Everything here is data: the defaults below only seed a fresh config file
//! (`~/.config/chud/config.json`). Machine specific values (proxy address,
//! Firefox profile path, UA version, font) are detected or left empty, never
//! baked in. Every field has a serde default, so a partial/hand written config
//! still loads instead of being silently replaced.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` atomically: a unique temp file in the same directory
/// is written, synced and renamed over the target. A concurrent reader (for
/// example a second chud window) sees either the old or the new complete file,
/// never a half-written JSON document.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let mut last_err = None;
    for _ in 0..16 {
        let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".{}.tmp-{}-{}", name, std::process::id(), seq));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(mut f) => {
                let res = f
                    .write_all(bytes)
                    .and_then(|_| f.sync_all())
                    .and_then(|_| std::fs::rename(&tmp, path));
                if res.is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
                return res;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not create temp file",
        )
    }))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteCfg {
    pub base: String,
    pub cdn: Option<String>,
    pub kind: String,
    pub need_cookie: bool,
    pub need_proxy: bool,
    pub boards_url: Option<String>,
    /// Base URL of a FoolFuuka archive used for closed boards (4chan /gif/, /hc/,
    /// /hm/, /r/, /s/, /soc/ as of 2027-01).
    pub archive_base: Option<String>,
}

impl Default for SiteCfg {
    fn default() -> Self {
        SiteCfg {
            base: String::new(),
            cdn: None,
            kind: "vichan_a".into(),
            need_cookie: false,
            need_proxy: false,
            boards_url: None,
            archive_base: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub site: String,
    pub theme: String,
    /// SOCKS/HTTP proxy URL, empty = direct connection.
    pub proxy: String,
    /// Send every site through the proxy (not just `proxy_sites` / `need_proxy`).
    pub proxy_all: bool,
    /// Extra sites that should use the proxy (on top of per-site `need_proxy`).
    pub proxy_sites: Vec<String>,
    /// Firefox profile directory with cookies.sqlite; empty = no cookies.
    pub firefox_profile: String,
    pub user_agent: String,
    /// Font file; empty = autodetect a monospace font.
    pub font: String,
    /// UI language code ("en", "ru", "de", "es", "fr", "zh"); empty = "en".
    pub lang: String,
    pub save_dir: String,
    /// Player command for videos ("mpv" by default). The cached file path is
    /// appended as the last argument unless the command contains `{file}`;
    /// `{name}` expands to the attachment file name.
    pub player_cmd: String,
    /// External editor command for writing posts. Empty means $VISUAL, then
    /// $EDITOR, else `vi`; the temp file path is appended unless `{file}` is present.
    pub editor_cmd: String,
    pub sites: BTreeMap<String, SiteCfg>,
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_else(|_| ".".into())
}

pub fn default_save_dir() -> String {
    format!("{}/Pictures/chud", home())
}

pub fn default_player_cmd() -> String {
    "mpv".into()
}

fn firefox_root() -> PathBuf {
    PathBuf::from(home()).join(".mozilla/firefox")
}

/// Pick a Firefox profile directory that actually has a cookies database.
/// Preference: names containing "default" (but not "dev-edition"), then the
/// most recently modified cookies.sqlite. Returns "" when there is none.
pub fn find_firefox_profile() -> String {
    let root = firefox_root();
    let rd = match std::fs::read_dir(&root) {
        Ok(r) => r,
        Err(_) => return String::new(),
    };
    let mut best: Option<(i32, u64, String)> = None;
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let db = p.join("cookies.sqlite");
        let meta = match std::fs::metadata(&db) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let name = e.file_name().to_string_lossy().to_string();
        let mut score = 0;
        let low = name.to_lowercase();
        if low.contains("default") {
            score += 3;
        }
        if low.contains("dev-edition") || low.contains("test") {
            score -= 2;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cand = (score, mtime, p.display().to_string());
        if best
            .as_ref()
            .map_or(true, |b| (cand.0, cand.1) > (b.0, b.1))
        {
            best = Some(cand);
        }
    }
    best.map(|(_, _, p)| p).unwrap_or_default()
}

/// Derive a Firefox-matching User-Agent from the profile's compatibility.ini
/// (Cloudflare's cf_clearance is bound to the browser version).
pub fn detect_firefox_ua(profile: &str) -> String {
    if profile.is_empty() {
        return String::new();
    }
    let ini = match std::fs::read_to_string(Path::new(profile).join("compatibility.ini")) {
        Ok(s) => s,
        Err(_) => return String::new(),
    };
    let mut ver = String::new();
    for line in ini.lines() {
        if let Some(v) = line.strip_prefix("LastVersion=") {
            ver = v.to_string();
            break;
        }
        if let Some(v) = line.strip_prefix("Version=") {
            ver = v.to_string();
        }
    }
    let major: String = ver.chars().take_while(|c| c.is_ascii_digit()).collect();
    if major.is_empty() {
        return String::new();
    }
    format!(
        "Mozilla/5.0 (X11; Linux x86_64; rv:{}.0) Gecko/20100101 Firefox/{}.0",
        major, major
    )
}

fn site(base: &str, kind: &str) -> SiteCfg {
    SiteCfg {
        base: base.into(),
        cdn: None,
        kind: kind.into(),
        need_cookie: false,
        need_proxy: false,
        boards_url: None,
        archive_base: None,
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut sites = BTreeMap::new();
        let mut c4 = site("https://a.4cdn.org", "chan4");
        c4.need_proxy = true;
        c4.cdn = Some("https://i.4cdn.org".into());
        c4.boards_url = Some("https://a.4cdn.org/boards.json".into());
        c4.archive_base = Some("https://archived.moe".into());
        sites.insert("4chan".into(), c4);
        let mut dv = site("https://2ch.su", "dvach");
        dv.boards_url = Some("https://2ch.su/api/mobile/v2/boards".into());
        sites.insert("dvach".into(), dv);
        let mut lain = site("https://lainchan.org", "vichan_a");
        lain.boards_url = Some("https://lainchan.org/".into());
        sites.insert("lainchan".into(), lain);
        let mut lefty = site("https://leftypol.org", "vichan_a");
        lefty.need_cookie = true;
        lefty.need_proxy = true;
        lefty.boards_url = Some("https://leftypol.org/".into());
        sites.insert("leftypol".into(), lefty);
        let mut end = site("https://endchan.org", "vichan_b");
        end.need_proxy = true;
        sites.insert("endchan".into(), end);
        let mut kohl = site("https://kohlchan.net", "vichan_b");
        kohl.need_proxy = true;
        sites.insert("kohlchan".into(), kohl);
        let profile = find_firefox_profile();
        Config {
            site: "dvach".into(),
            theme: "catppuccin".into(),
            proxy: String::new(),
            proxy_all: false,
            proxy_sites: Vec::new(),
            user_agent: detect_firefox_ua(&profile),
            firefox_profile: profile,
            font: String::new(),
            lang: "en".into(),
            save_dir: default_save_dir(),
            player_cmd: default_player_cmd(),
            editor_cmd: String::new(),
            sites,
        }
    }
}

/// `(parse error, backup path)` of the last unreadable config file.
type Issue = (String, String);

static LOAD_ISSUE: OnceLock<Mutex<Option<Issue>>> = OnceLock::new();

fn warn_slot() -> &'static Mutex<Option<Issue>> {
    LOAD_ISSUE.get_or_init(|| Mutex::new(None))
}

/// Details about the last `Config::load()` problem (bad JSON etc.), if any.
/// The caller formats it in the UI language, see `i18n::tf`.
pub fn last_load_issue() -> Option<Issue> {
    warn_slot().lock().ok().and_then(|g| g.clone())
}

fn set_issue(w: Option<Issue>) {
    if let Ok(mut g) = warn_slot().lock() {
        *g = w;
    }
}

impl Config {
    pub fn dir() -> PathBuf {
        PathBuf::from(home()).join(".config/chud")
    }
    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }
    /// chud's own cookie jar (cookies received from sites: usercode_auth, op_*, …).
    pub fn cookies_path() -> PathBuf {
        Self::dir().join("cookies.json")
    }
    /// Config location used before the reader was renamed (chanreader). A file
    /// found there is copied to the current location once, so an upgrade keeps
    /// proxy, site and font settings.
    fn legacy_path() -> PathBuf {
        PathBuf::from(home()).join(".config/chanreader/config.json")
    }
    fn migrate_cfg(old: &Path, new: &Path) -> bool {
        if new.exists() {
            return false;
        }
        let s = match std::fs::read_to_string(old) {
            Ok(s) => s,
            Err(_) => return false,
        };
        if let Some(parent) = new.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        atomic_write(new, s.as_bytes()).is_ok()
    }
    fn migrate_legacy() {
        Self::migrate_cfg(&Self::legacy_path(), &Self::path());
    }
    pub fn load() -> Config {
        Self::migrate_legacy();
        let p = Self::path();
        match std::fs::read_to_string(&p) {
            Ok(s) => match serde_json::from_str::<Config>(&s) {
                Ok(mut c) => {
                    set_issue(None);
                    c.normalize();
                    c
                }
                Err(e) => {
                    // Keep the user's file: copy it aside, then continue on defaults.
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let backup = Self::dir().join(format!("config.json.bak-{}", ts));
                    let _ = std::fs::write(&backup, &s);
                    let err = e.to_string();
                    let bak = backup.display().to_string();
                    eprintln!(
                        "chud: config.json could not be parsed ({err}); using defaults, the old file was saved as {bak}"
                    );
                    set_issue(Some((err, bak)));
                    let c = Config::default();
                    c.save();
                    c
                }
            },
            Err(_) => {
                set_issue(None);
                let c = Config::default();
                c.save();
                c
            }
        }
    }
    /// Fill fields added after a config file was written (older configs have
    /// no `archive_base` on the 4chan site).
    fn normalize(&mut self) {
        for scfg in self.sites.values_mut() {
            if scfg.kind == "chan4" && scfg.archive_base.is_none() {
                scfg.archive_base = Some("https://archived.moe".into());
            }
            // dvach lives on 2ch.su / 2ch.org; rewrite any other (legacy) host.
            if scfg.kind == "dvach" {
                let host = scfg
                    .base
                    .split("://")
                    .nth(1)
                    .unwrap_or("")
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let ok = |h: &str| {
                    h == "2ch.su"
                        || h.ends_with(".2ch.su")
                        || h == "2ch.org"
                        || h.ends_with(".2ch.org")
                };
                if !ok(&host) {
                    let old = host.clone();
                    scfg.base = "https://2ch.su".into();
                    if let Some(bu) = &scfg.boards_url {
                        if !old.is_empty() && bu.contains(&old) {
                            scfg.boards_url = Some(bu.replace(&old, "2ch.su"));
                        }
                    }
                }
            }
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(Self::dir());
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = atomic_write(&Self::path(), s.as_bytes());
        }
    }
    /// Should requests to this site go through the proxy?
    pub fn use_proxy(&self, site: &str) -> bool {
        if self.proxy.trim().is_empty() {
            return false;
        }
        if self.proxy_all {
            return true;
        }
        match self.sites.get(site) {
            Some(cfg) => cfg.need_proxy || self.proxy_sites.iter().any(|s| s == site),
            None => false,
        }
    }
    pub fn site_cfg(&self, site: &str) -> Option<&SiteCfg> {
        self.sites.get(site)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_completely_and_leaves_no_temp() {
        let base = std::env::temp_dir().join(format!("chud-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join("config.json");
        std::fs::write(&path, "old").unwrap();
        atomic_write(&path, b"{\"full\":true}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"full\":true}");
        let names: Vec<String> = std::fs::read_dir(&base)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["config.json".to_string()]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn legacy_config_is_copied_once() {
        let base = std::env::temp_dir().join(format!("chud-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let old = base.join("old/config.json");
        let new = base.join("new/config.json");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "{\"proxy\":\"socks5h://127.0.0.1:9050\"}").unwrap();
        assert!(Config::migrate_cfg(&old, &new), "copies the old file");
        assert_eq!(
            std::fs::read_to_string(&new).unwrap(),
            std::fs::read_to_string(&old).unwrap()
        );
        std::fs::write(&new, "{}").unwrap();
        assert!(!Config::migrate_cfg(&old, &new), "never overwrites");
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn partial_config_keeps_given_fields() {
        let c: Config = serde_json::from_str(r#"{"proxy":"socks5://127.0.0.1:1"}"#).unwrap();
        assert_eq!(c.proxy, "socks5://127.0.0.1:1");
        // untouched fields fall back to defaults, not to an empty struct
        assert_eq!(c.site, "dvach");
        assert!(c.sites.contains_key("dvach"));
        assert!(!c.proxy_all);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let c: Config = serde_json::from_str(
            r#"{"proxy":"","future_field":123,"sites":{"x":{"base":"https://x"}}}"#,
        )
        .unwrap();
        assert_eq!(c.sites["x"].base, "https://x");
        assert_eq!(c.sites["x"].kind, "vichan_a");
        assert!(!c.sites["x"].need_proxy);
    }

    #[test]
    fn proxy_rules() {
        let mut c = Config::default();
        assert!(!c.use_proxy("dvach"));
        assert!(!c.use_proxy("4chan"), "empty proxy never proxies");
        c.proxy = "socks5h://127.0.0.1:9050".into();
        assert!(c.use_proxy("4chan"), "need_proxy site");
        assert!(!c.use_proxy("dvach"), "direct site stays direct");
        c.proxy_sites.push("dvach".into());
        assert!(c.use_proxy("dvach"));
        c.proxy_all = true;
        assert!(c.use_proxy("lainchan"));
        c.proxy.clear();
        assert!(!c.use_proxy("lainchan"));
    }

    #[test]
    fn defaults_are_not_machine_specific() {
        let c = Config::default();
        // proxy is never preset: it only comes from the config file
        assert!(c.proxy.is_empty());
        assert!(c.proxy_sites.is_empty());
        assert!(!c.proxy_all);
        assert!(c.font.is_empty(), "font is autodetected, not hardcoded");
        assert_eq!(c.lang, "en", "UI language defaults to English");
        // firefox profile / UA are detected from ~/.mozilla/firefox, if present
        let detected = find_firefox_profile();
        assert_eq!(c.firefox_profile, detected);
        assert_eq!(c.user_agent, detect_firefox_ua(&detected));
        if !detected.is_empty() {
            assert!(std::path::Path::new(&detected)
                .join("cookies.sqlite")
                .exists());
            assert!(detected.starts_with(&firefox_root().display().to_string()));
        }
    }

    #[test]
    fn firefox_ua_from_compatibility_ini() {
        let dir = std::env::temp_dir().join(format!("crcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("compatibility.ini"),
            "[Compatibility]\nLastVersion=152.0.3_20260101000000/20260101000000\n",
        )
        .unwrap();
        assert_eq!(
            detect_firefox_ua(dir.display().to_string().as_str()),
            "Mozilla/5.0 (X11; Linux x86_64; rv:152.0) Gecko/20100101 Firefox/152.0"
        );
        assert_eq!(detect_firefox_ua(""), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
