//! dvach (2ch.su / 2ch.org) posting: emoji captcha, proof-of-work challenge and
//! the multipart `/user/posting` request. The HTTP client carries the cookie
//! jar, so usercode/OP cookies returned by the server are kept for later posts.

use std::path::PathBuf;

use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha512};

use crate::config::SiteCfg;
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
}
