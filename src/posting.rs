//! Site posting backends: dvach (2ch.su / 2ch.org) with its emoji captcha and
//! sha512 proof-of-work, and lainchan (vichan) with the hidden anti-bot form
//! fields. The HTTP client carries the cookie jar, so session cookies returned
//! by the server are kept for later posts.

use std::path::PathBuf;

use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha512};

use crate::config::SiteCfg;
use crate::htmltext::decode_entities;
use crate::http::Client;

#[derive(Clone, Debug, Default)]
pub struct CaptchaChallenge {
    pub hash: String,
    pub limit: u64,
    pub template: String,
}

#[derive(Clone, Debug)]
pub struct CaptchaData {
    pub id: String,
    pub challenge: CaptchaChallenge,
    /// Decoded PNG bytes for the 300x100 challenge picture and its 8 icons.
    pub image_png: Vec<u8>,
    pub keyboard_png: Vec<Vec<u8>>,
    /// Base64 of each icon as returned by the server; stable icon identity.
    pub keyboard_b64: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum PostOutcome {
    /// The server accepted the post. `num` is the new post number; `thread`
    /// is the thread number (same as the reply target, or the new OP).
    Posted { num: u64, thread: u64 },
    /// The captcha selection was rejected or a needed icon vanished from the
    /// re-randomised keyboard: fetch a fresh captcha and let the user answer again.
    CaptchaRetry(String),
    /// Posting failed with a server error code/message (thread closed, too fast…).
    Failed(i64, String),
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn u(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(x)) => x.parse().unwrap_or(0),
        _ => 0,
    }
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str::<Value>(text).map_err(|e| {
        format!(
            "json: {} (head: {:?})",
            e,
            text.chars().take(80).collect::<String>()
        )
    })
}

fn decode_b64(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(s.trim())
        .map_err(|e| format!("base64: {e}"))
}

fn base(cfg: &SiteCfg) -> String {
    cfg.base.trim_end_matches('/').to_string()
}

/// Fetch a fresh emoji captcha: `/id` gives the token, challenge and TTL, then
/// `/show?id=` gives the picture and the current 8-icon keyboard.
pub fn start_captcha(http: &Client, cfg: &SiteCfg) -> Result<CaptchaData, String> {
    let base = base(cfg);
    let id_txt = http.get_text(&format!("{}/api/captcha/emoji/id", base))?;
    let id_json = parse_json(&id_txt)?;
    let result = id_json.get("result").and_then(|v| v.as_i64()).unwrap_or(0);
    if result == -1 {
        return Err("captcha: too many requests, try again in a few seconds".into());
    }
    if result != 1 {
        let kind = s(&id_json, "type");
        return Err(format!(
            "captcha: unexpected response (result {result}, type {kind:?})"
        ));
    }
    let id = s(&id_json, "id");
    if id.is_empty() {
        return Err("captcha: empty captcha id".into());
    }
    let ch = id_json.get("challenge").cloned().unwrap_or(Value::Null);
    let challenge = CaptchaChallenge {
        hash: s(&ch, "hash"),
        limit: u(&ch, "limit"),
        template: s(&ch, "template"),
    };
    if challenge.hash.is_empty() || challenge.template.is_empty() {
        return Err("captcha: missing proof-of-work challenge".into());
    }
    let show_txt = http.get_text(&format!("{}/api/captcha/emoji/show?id={}", base, id))?;
    let show = parse_json(&show_txt)?;
    if let Some(err) = show.get("error") {
        return Err(format!("captcha show: {}", compact_error(err)));
    }
    let image_b64 = s(&show, "image");
    let image_png = decode_b64(&image_b64)?;
    let mut keyboard_png = Vec::new();
    let mut keyboard_b64 = Vec::new();
    if let Some(Value::Array(arr)) = show.get("keyboard") {
        for item in arr {
            let b64 = item.as_str().unwrap_or("").to_string();
            if b64.is_empty() {
                continue;
            }
            keyboard_png.push(decode_b64(&b64)?);
            keyboard_b64.push(b64);
        }
    }
    if keyboard_b64.is_empty() {
        return Err("captcha: empty keyboard".into());
    }
    Ok(CaptchaData {
        id,
        challenge,
        image_png,
        keyboard_png,
        keyboard_b64,
    })
}

fn compact_error(v: &Value) -> String {
    if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
        if let Some(code) = v.get("code").and_then(|c| c.as_i64()) {
            return format!("{code}: {msg}");
        }
        return msg.to_string();
    }
    v.to_string()
}

/// Find the index of a target icon in the current keyboard; also returns the
/// position of that target in the remaining list (duplicates stay possible).
fn find_target(kb: &[String], targets: &[String]) -> Option<(usize, usize)> {
    for (i, icon) in kb.iter().enumerate() {
        if let Some(pos) = targets.iter().position(|t| t == icon) {
            return Some((i, pos));
        }
    }
    None
}

/// Solve the emoji captcha using target icon identities from the initial
/// keyboard, following the re-randomised keyboards and finally solve the
/// sha512 proof-of-work. Returns the `emoji_captcha_id` form token + PoW index.
fn solve_captcha(
    http: &Client,
    cfg: &SiteCfg,
    id: &str,
    challenge: &CaptchaChallenge,
    initial_kb: &[String],
    target_indices: &[usize],
) -> Result<(String, u64), SolveError> {
    let base = base(cfg);
    let mut targets: Vec<String> = Vec::new();
    for &idx in target_indices {
        let Some(b64) = initial_kb.get(idx) else {
            return Err(SolveError::Retry("captcha: icon index out of range".into()));
        };
        if !targets.contains(b64) {
            targets.push(b64.clone());
        }
    }
    if targets.is_empty() {
        return Err(SolveError::Retry("captcha: no icons selected".into()));
    }
    let mut kb: Vec<String> = initial_kb.to_vec();
    let mut token: Option<String> = None;
    for _round in 0..16 {
        let Some((idx, target_pos)) = find_target(&kb, &targets) else {
            return Err(SolveError::Retry(
                "captcha: a selected icon is not in the current keyboard".into(),
            ));
        };
        let payload = serde_json::json!({
            "captchaTokenID": id,
            "emojiNumber": idx,
        });
        let (status, body) = http
            .post_json(
                &format!("{}/api/captcha/emoji/click", base),
                &payload.to_string(),
            )
            .map_err(SolveError::Fail)?;
        if status != 200 {
            // an expired captcha often answers with a non-JSON page: just ask for a new one
            let text = String::from_utf8_lossy(&body);
            return Err(SolveError::Retry(format!(
                "captcha click: HTTP {}: {}",
                status,
                text.chars().take(120).collect::<String>()
            )));
        }
        let json = match parse_json(&String::from_utf8_lossy(&body)) {
            Ok(j) => j,
            Err(e) => return Err(SolveError::Retry(format!("captcha expired? {e}"))),
        };
        if let Some(success) = json.get("success").and_then(|v| v.as_str()) {
            token = Some(success.to_string());
            break;
        }
        if let Some(err) = json.get("error") {
            return Err(SolveError::Retry(compact_error(err)));
        }
        if let Some(Value::Array(arr)) = json.get("keyboard") {
            let mut next_kb = Vec::new();
            for item in arr {
                if let Some(b64) = item.as_str() {
                    next_kb.push(b64.to_string());
                }
            }
            if next_kb.is_empty() {
                return Err(SolveError::Retry("captcha: empty keyboard".into()));
            }
            kb = next_kb;
        } else {
            return Err(SolveError::Retry(format!(
                "captcha click: unexpected response {}",
                String::from_utf8_lossy(&body)
                    .chars()
                    .take(120)
                    .collect::<String>()
            )));
        }
        targets.remove(target_pos);
    }
    let Some(token) = token else {
        return Err(SolveError::Retry(
            "captcha: selection was not accepted".into(),
        ));
    };
    let pow = solve_pow(challenge).map_err(SolveError::Retry)?;
    Ok((token, pow))
}

enum SolveError {
    Fail(String),
    Retry(String),
}

fn solve_pow(ch: &CaptchaChallenge) -> Result<u64, String> {
    let limit = ch.limit.max(1);
    for i in 0..limit {
        let candidate = ch.template.replace("%d", &i.to_string());
        let digest = Sha512::digest(candidate.as_bytes());
        let mut hex = String::with_capacity(128);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{:02x}", b);
        }
        if hex.eq_ignore_ascii_case(&ch.hash) {
            return Ok(i);
        }
    }
    Err("captcha: proof-of-work challenge not solved".into())
}

/// Solve the captcha and submit the post to dvach. `target_indices` are
/// 0-based indices into the initial keyboard shown in the UI.
#[allow(clippy::too_many_arguments)]
pub fn post_dvach(
    http: &Client,
    cfg: &SiteCfg,
    board: &str,
    thread: u64,
    text: &str,
    files: &[PathBuf],
    id: &str,
    challenge: &CaptchaChallenge,
    initial_kb: &[String],
    target_indices: &[usize],
) -> Result<PostOutcome, String> {
    let (captcha_token, pow) =
        match solve_captcha(http, cfg, id, challenge, initial_kb, target_indices) {
            Ok(v) => v,
            Err(SolveError::Fail(e)) => return Err(e),
            Err(SolveError::Retry(e)) => return Ok(PostOutcome::CaptchaRetry(e)),
        };
    let base = base(cfg);
    let url = format!("{}/user/posting?nc=1", base);
    let thread_s = thread.to_string();
    let pow_s = pow.to_string();
    let fields: Vec<(String, String)> = vec![
        ("task".into(), "post".into()),
        ("board".into(), board.into()),
        ("thread".into(), thread_s),
        ("usercode".into(), String::new()),
        ("captcha_type".into(), "emoji_captcha".into()),
        ("emoji_captcha_id".into(), captcha_token),
        ("makaka_id".into(), String::new()),
        ("makaka_answer".into(), String::new()),
        ("name".into(), String::new()),
        ("email".into(), String::new()),
        ("subject".into(), String::new()),
        ("tags".into(), String::new()),
        ("comment".into(), text.into()),
        ("icon".into(), "-1".into()),
        ("sticker0".into(), String::new()),
        ("2ch_challenge".into(), pow_s),
    ];
    let headers: Vec<(&str, &str)> = vec![
        ("Accept", "application/json, text/javascript, */*; q=0.01"),
        ("X-Requested-With", "XMLHttpRequest"),
    ];
    let (status, body) = http.post_multipart(&url, &fields, "file[]", files, &headers)?;
    let body_txt = String::from_utf8_lossy(&body).into_owned();
    if status != 200 {
        return Err(format!(
            "HTTP {}: {}",
            status,
            body_txt.chars().take(160).collect::<String>()
        ));
    }
    let json = parse_json(&body_txt)?;
    let result = json.get("result").and_then(|v| v.as_i64()).unwrap_or(0);
    if result == 1 {
        let num = u(&json, "num");
        let new_thread = u(&json, "thread");
        let thread_no = if new_thread > 0 {
            new_thread
        } else if thread > 0 {
            thread
        } else {
            num
        };
        let post_no = if num > 0 { num } else { new_thread };
        return Ok(PostOutcome::Posted {
            num: post_no,
            thread: thread_no,
        });
    }
    if let Some(err) = json.get("error") {
        let code = err.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
        let message = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("unknown error")
            .to_string();
        if matches!(code, -5 | 21 | 22) {
            return Ok(PostOutcome::CaptchaRetry(format!("{}: {}", code, message)));
        }
        return Ok(PostOutcome::Failed(code, message));
    }
    Err(format!(
        "unexpected posting response: {}",
        body_txt.chars().take(160).collect::<String>()
    ))
}

fn is_lainchan(cfg: &SiteCfg) -> bool {
    cfg.kind == "vichan_a" && cfg.base.to_ascii_lowercase().contains("lainchan")
}

/// Whether this site has a posting backend implemented in chud.
pub fn supports_posting(cfg: &SiteCfg) -> bool {
    cfg.kind == "dvach" || is_lainchan(cfg)
}

fn encode_path_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Extract attributes from one HTML open tag (`<input ...>`), preserving
/// non-ASCII names such as the emoji anti-bot field names vichan generates.
fn parse_tag_attrs(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let mut i = 0usize;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let mut attrs = Vec::new();
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            break;
        }
        let name_start = i;
        while i < b.len()
            && !b[i].is_ascii_whitespace()
            && b[i] != b'='
            && b[i] != b'>'
            && b[i] != b'/'
        {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = decode_entities(&tag[name_start..i]).to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let quote = b[i];
                i += 1;
                let value_start = i;
                while i < b.len() && b[i] != quote {
                    i += 1;
                }
                value = tag[value_start..i].to_string();
                if i < b.len() {
                    i += 1;
                }
            } else {
                let value_start = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                    i += 1;
                }
                value = tag[value_start..i].to_string();
            }
            value = decode_entities(&value);
        }
        attrs.push((name, value));
    }
    attrs
}

fn attr_value<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let b = html.as_bytes();
    let mut i = start + 1;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == q {
                quote = None;
            }
        } else if b[i] == b'"' || b[i] == b'\'' {
            quote = Some(b[i]);
        } else if b[i] == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Parse the `<form name="post">` of a vichan board/thread page into the hidden
/// anti-bot fields that must be echoed back. File inputs, checkboxes and radio
/// inputs are skipped (files are attached separately and `spoiler` is set
/// explicitly by the caller).
fn parse_vichan_form_fields(html: &str) -> Option<Vec<(String, String)>> {
    let low = html.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = low[pos..].find("<form") {
        let start = pos + rel;
        let after = start + 5;
        if after < low.len()
            && !low.as_bytes()[after].is_ascii_whitespace()
            && low.as_bytes()[after] != b'>'
        {
            pos = after;
            continue;
        }
        let end = match find_tag_end(html, start) {
            Some(v) => v,
            None => return None,
        };
        let attrs = parse_tag_attrs(&html[start..=end]);
        if attr_value(&attrs, "name").map(|v| v.eq_ignore_ascii_case("post")) != Some(true) {
            pos = end + 1;
            continue;
        }
        let form_end = low[end + 1..]
            .find("</form>")
            .map(|i| end + 1 + i)
            .unwrap_or(html.len());
        let mut fields = Vec::new();
        let mut i = end + 1;
        while i < form_end {
            let Some(lt_rel) = html[i..form_end].find('<') else {
                break;
            };
            let lt = i + lt_rel;
            let rest_low = &low[lt..form_end];
            if rest_low.starts_with("<input") {
                let after_tag = lt + 6;
                let boundary_ok = after_tag >= form_end
                    || low.as_bytes()[after_tag].is_ascii_whitespace()
                    || low.as_bytes()[after_tag] == b'/'
                    || low.as_bytes()[after_tag] == b'>';
                if !boundary_ok {
                    i = after_tag;
                    continue;
                }
                let Some(tag_end) = find_tag_end(html, lt) else {
                    break;
                };
                if tag_end >= form_end {
                    break;
                }
                let attrs = parse_tag_attrs(&html[lt..=tag_end]);
                let name = attr_value(&attrs, "name").unwrap_or("").to_string();
                let typ = attr_value(&attrs, "type")
                    .unwrap_or("text")
                    .to_ascii_lowercase();
                if !name.is_empty() && !matches!(typ.as_str(), "file" | "checkbox" | "radio") {
                    let value = attr_value(&attrs, "value").unwrap_or("").to_string();
                    fields.push((name, value));
                }
                i = tag_end + 1;
                continue;
            }
            if rest_low.starts_with("<textarea") {
                let after_tag = lt + 9;
                let boundary_ok = after_tag >= form_end
                    || low.as_bytes()[after_tag].is_ascii_whitespace()
                    || low.as_bytes()[after_tag] == b'>';
                if !boundary_ok {
                    i = after_tag;
                    continue;
                }
                let Some(tag_end) = find_tag_end(html, lt) else {
                    break;
                };
                if tag_end >= form_end {
                    break;
                }
                let attrs = parse_tag_attrs(&html[lt..=tag_end]);
                let name = attr_value(&attrs, "name").unwrap_or("").to_string();
                let close_rel = low[tag_end + 1..form_end].find("</textarea>");
                let content_end = close_rel.map(|r| tag_end + 1 + r).unwrap_or(form_end);
                if !name.is_empty() {
                    let raw = &html[tag_end + 1..content_end];
                    fields.push((name, decode_entities(raw).trim().to_string()));
                }
                i = if close_rel.is_some() {
                    content_end + "</textarea>".len()
                } else {
                    form_end
                };
                continue;
            }
            i = lt + 1;
        }
        return Some(fields);
    }
    None
}

fn set_field(fields: &mut Vec<(String, String)>, key: &str, value: String) {
    let mut found = false;
    let mut i = 0usize;
    while i < fields.len() {
        if fields[i].0 == key {
            if !found {
                fields[i].1 = value.clone();
                found = true;
                i += 1;
            } else {
                fields.remove(i);
            }
        } else {
            i += 1;
        }
    }
    if !found {
        fields.push((key.to_string(), value));
    }
}

fn remove_field(fields: &mut Vec<(String, String)>, key: &str) {
    fields.retain(|(k, _)| k != key);
}

fn random_password() -> String {
    use std::io::Read as _;
    let mut buf = [0u8; 8];
    let mut seed: u64 = 0;
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
        seed = u64::from_le_bytes(buf);
    }
    if seed == 0 {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        seed = t ^ ((std::process::id() as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15;
    }
    let mut x = seed;
    let mut out = String::with_capacity(16);
    while out.len() < 16 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push_str(&(x as u32 & 0xffff).to_string());
        if out.len() > 16 {
            out.truncate(16);
        }
    }
    while out.len() < 16 {
        out.push('0');
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn lainchan_error(html: &str) -> Option<String> {
    let low = html.to_ascii_lowercase();
    let h1 = low.find("<h1")?;
    let h1_end = find_tag_end(html, h1)?;
    let h1_close_rel = low[h1_end + 1..].find("</h1>")?;
    let h1_text = strip_tags(&html[h1_end + 1..h1_end + 1 + h1_close_rel])
        .trim()
        .to_string();
    if !h1_text.eq_ignore_ascii_case("error") {
        return None;
    }
    let after = h1_end + 1 + h1_close_rel + 5;
    let h2_rel = low[after..].find("<h2")?;
    let h2 = after + h2_rel;
    let h2_end = find_tag_end(html, h2)?;
    let h2_close_rel = low[h2_end + 1..].find("</h2>")?;
    let msg = decode_entities(&strip_tags(&html[h2_end + 1..h2_end + 1 + h2_close_rel]))
        .trim()
        .to_string();
    if msg.is_empty() {
        None
    } else {
        Some(msg)
    }
}

fn parse_vichan_location(location: &str, reply_thread: u64) -> Option<(u64, u64)> {
    let (without_frag, frag) = match location.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (location, None),
    };
    let lower = without_frag.to_ascii_lowercase();
    let res_pos = lower
        .find("/res/")
        .map(|p| p + 5)
        .or_else(|| lower.strip_prefix("res/").map(|_| 4))?;
    let digits: String = without_frag[res_pos..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let thread_no: u64 = digits.parse().ok()?;
    if thread_no == 0 {
        return None;
    }
    let post_no = frag
        .and_then(|f| {
            let t = f.trim_start_matches(['q', 'p']);
            let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .unwrap_or(if reply_thread == 0 {
            thread_no
        } else {
            reply_thread
        });
    Some((thread_no, post_no))
}

/// Post to lainchan (vichan): fetch the board/thread page right before sending
/// (the hidden anti-bot fields expire), echo all of its `<form name="post">`
/// inputs back with the real message/files, and read the new thread/post number
/// from the redirect's `Location` header (ureq would drop the fragment).
pub fn post_lainchan(
    http: &Client,
    cfg: &SiteCfg,
    board: &str,
    thread: u64,
    text: &str,
    files: &[PathBuf],
) -> Result<PostOutcome, String> {
    if files.len() > 3 {
        return Err("lainchan supports at most 3 files".into());
    }
    let base = base(cfg);
    let board_seg = encode_path_segment(board);
    let page_url = if thread > 0 {
        format!("{}/{}/res/{}.html", base, board_seg, thread)
    } else {
        format!("{}/{}/", base, board_seg)
    };
    let html = http.get_text(&page_url)?;
    let mut fields = parse_vichan_form_fields(&html)
        .ok_or_else(|| "lainchan: posting form not found on page".to_string())?;
    set_field(&mut fields, "board", board.to_string());
    if thread > 0 {
        set_field(&mut fields, "thread", thread.to_string());
    } else {
        remove_field(&mut fields, "thread");
    }
    set_field(&mut fields, "name", String::new());
    set_field(&mut fields, "email", String::new());
    set_field(&mut fields, "subject", String::new());
    set_field(&mut fields, "body", text.to_string());
    set_field(&mut fields, "password", random_password());
    let named_files: Vec<(String, PathBuf)> = files
        .iter()
        .enumerate()
        .map(|(i, p)| (format!("file{}", i + 1), p.clone()))
        .collect();
    let post_url = format!("{}/post.php", base);
    let headers: Vec<(&str, &str)> = vec![
        ("Referer", page_url.as_str()),
        ("Origin", base.as_str()),
        (
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        ),
    ];
    let (status, body, location) =
        http.post_multipart_named(&post_url, &fields, &named_files, &headers, false)?;
    let body_txt = String::from_utf8_lossy(&body).into_owned();
    if (300..400).contains(&status) {
        if let Some(loc) = location {
            if let Some((thread_no, post_no)) = parse_vichan_location(&loc, thread) {
                return Ok(PostOutcome::Posted {
                    num: post_no,
                    thread: thread_no,
                });
            }
            if let Some(msg) = lainchan_error(&body_txt) {
                return Err(msg);
            }
            return Err(format!(
                "lainchan: unexpected redirect location {:?}",
                loc.chars().take(120).collect::<String>()
            ));
        }
    }
    if let Some(msg) = lainchan_error(&body_txt) {
        return Err(msg);
    }
    if body_txt.contains("\"captcha\"") && body_txt.contains("true") {
        return Err("lainchan requires a captcha, which is not supported".into());
    }
    if status != 200 {
        return Err(format!(
            "HTTP {}: {}",
            status,
            body_txt.chars().take(160).collect::<String>()
        ));
    }
    Err(format!(
        "unexpected lainchan posting response: {}",
        body_txt.chars().take(160).collect::<String>()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pow_finds_the_preimage() {
        let template = "abc%def".to_string();
        let answer = 7u64;
        let candidate = template.replace("%d", &answer.to_string());
        let digest = Sha512::digest(candidate.as_bytes());
        let mut hex = String::new();
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{:02x}", b);
        }
        let ch = CaptchaChallenge {
            hash: hex,
            limit: 100,
            template,
        };
        assert_eq!(solve_pow(&ch).unwrap(), answer);
    }

    #[test]
    fn target_index_selects_the_icon_in_a_new_order() {
        let kb = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let targets = vec!["c".to_string(), "a".to_string()];
        assert_eq!(find_target(&kb, &targets), Some((0, 1)));
        let next = vec!["x".to_string(), "c".to_string(), "a".to_string()];
        assert_eq!(find_target(&next, &["c".to_string()]), Some((1, 0)));
        assert_eq!(find_target(&next, &["q".to_string()]), None);
    }
    #[test]
    fn lainchan_form_fields_are_extracted() {
        let html = r#"<html><body><form name="other"><input name="x" value="1"></form>
<form name="post" action="/post.php"><input type="hidden" name="thread" value="1">
<div style="display:none"><input type="text" name="a⛔b" value="q&#039;w&lt;e&amp;r"></div>
<textarea name="message" style="display:none">84831</textarea>
<input type="text" name="name" value="old"><input type="file" name="file1">
<input type="checkbox" name="spoiler"><input type="submit" name="post" value="Post">
<input type="hidden" name="hash" value="abc123"></form></body></html>"#;
        let f = parse_vichan_form_fields(html).expect("form");
        let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("a⛔b"), Some("q'w<e&r"));
        assert_eq!(get("message"), Some("84831"));
        assert_eq!(get("hash"), Some("abc123"));
        assert_eq!(get("post"), Some("Post"));
        assert_eq!(get("file1"), None);
        assert_eq!(get("spoiler"), None);
    }

    #[test]
    fn lainchan_redirect_and_error_parsing() {
        assert_eq!(
            parse_vichan_location("https://lainchan.org/r/res/1.html#q42", 1),
            Some((1, 42))
        );
        assert_eq!(parse_vichan_location("/r/res/9.html#77", 9), Some((9, 77)));
        assert_eq!(parse_vichan_location("/r/res/9.html", 9), Some((9, 9)));
        assert_eq!(parse_vichan_location("/r/res/12.html", 0), Some((12, 12)));
        let html = "<html><h1>Error</h1><p>x</p><h2>Spam detected &amp; blocked</h2></html>";
        assert_eq!(
            lainchan_error(html).as_deref(),
            Some("Spam detected & blocked")
        );
        assert_eq!(lainchan_error("<html>ok</html>"), None);
    }

    #[test]
    fn set_field_replaces_without_duplicates() {
        let mut f = vec![
            ("board".to_string(), "old".to_string()),
            ("hash".to_string(), "h".to_string()),
            ("board".to_string(), "old2".to_string()),
        ];
        set_field(&mut f, "board", "new".to_string());
        assert_eq!(f.iter().filter(|(k, _)| k == "board").count(), 1);
        assert_eq!(f.iter().find(|(k, _)| k == "board").unwrap().1, "new");
        assert_eq!(f.iter().find(|(k, _)| k == "hash").unwrap().1, "h");
    }
}
