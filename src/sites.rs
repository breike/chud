//! Site adapters: 4chan, dvach (makaba), vichan A (lainchan, leftypol), vichan B (endchan, kohlchan).

use crate::config::{Config, SiteCfg};
use crate::htmltext::{html_to_text, parse_boards};
use crate::http::Client;
use crate::model::*;
use serde_json::Value;

pub trait Site {
    fn boards(&self, http: &Client, cfg: &SiteCfg) -> Result<Vec<Board>, String>;
    fn catalog(&self, http: &Client, cfg: &SiteCfg, board: &str) -> Result<Vec<Thread>, String>;
    fn thread(&self, http: &Client, cfg: &SiteCfg, board: &str, no: u64) -> Result<Thread, String>;
}

pub fn site_for(kind: &str) -> Box<dyn Site> {
    match kind {
        "chan4" => Box::new(Chan4),
        "dvach" => Box::new(Dvach),
        "vichan_b" => Box::new(VichanB),
        _ => Box::new(VichanA),
    }
}

// ---------- helpers ----------

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str::<Value>(text).map_err(|e| {
        format!(
            "json: {} (head: {:?})",
            e,
            text.chars().take(60).collect::<String>()
        )
    })
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn opt_s(v: &Value, k: &str) -> Option<String> {
    let x = s(v, k);
    if x.is_empty() {
        None
    } else {
        Some(x)
    }
}

fn n(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(x)) => x.as_u64().unwrap_or(0),
        Some(Value::String(x)) => x.parse().unwrap_or(0),
        _ => 0,
    }
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(v.get(k), Some(Value::Number(x)) if x.as_u64().unwrap_or(0) > 0)
        || matches!(v.get(k), Some(Value::Bool(true)))
}

fn abs(base: &str, path: &str) -> String {
    if path.starts_with("http") {
        path.to_string()
    } else if path.starts_with('/') {
        format!("{}{}", base.trim_end_matches('/'), path)
    } else {
        format!("{}/{}", base.trim_end_matches('/'), path)
    }
}

fn set_body(p: &mut Post, html: &str) {
    let (text, spans, refs) = html_to_text(html);
    p.text = text;
    p.spans = spans;
    p.refs = refs;
}

// ---------- 4chan ----------

struct Chan4;

impl Chan4 {
    fn cdn(cfg: &SiteCfg) -> String {
        cfg.cdn
            .clone()
            .unwrap_or_else(|| "https://i.4cdn.org".to_string())
    }

    fn file(v: &Value, board: &str, cdn: &str) -> Option<FileRef> {
        let tim = s(v, "tim");
        if tim.is_empty() {
            return None;
        }
        let ext = s(v, "ext");
        Some(FileRef {
            src: format!("{}/{}/{}{}", cdn, board, tim, ext),
            thumb: Some(format!("{}/{}/{}s.jpg", cdn, board, tim)),
            name: s(v, "filename"),
            size: n(v, "fsize"),
            w: n(v, "w") as u32,
            h: n(v, "h") as u32,
            spoiler: false,
            mime: String::new(),
        })
    }

    fn post(v: &Value, board: &str, cfg: &SiteCfg, op: bool) -> Post {
        let cdn = Self::cdn(cfg);
        let mut p = Post {
            no: n(v, "no"),
            name: s(v, "name"),
            subject: opt_s(v, "sub"),
            date: fmt_unix(n(v, "time") as i64),
            op,
            capcode: opt_s(v, "capcode"),
            ..Default::default()
        };
        set_body(&mut p, &s(v, "com"));
        if let Some(f) = Self::file(v, board, &cdn) {
            p.files.push(f);
        }
        if let Some(Value::Array(arr)) = v.get("files") {
            for f in arr {
                if let Some(fr) = Self::file(f, board, &cdn) {
                    p.files.push(fr);
                }
            }
        }
        p
    }

    fn thread_from(v: &Value, board: &str, cfg: &SiteCfg) -> Thread {
        Thread {
            no: n(v, "no"),
            board: board.to_string(),
            subject: s(v, "sub"),
            replies: n(v, "replies") as u32,
            images: n(v, "images") as u32,
            sticky: truthy(v, "sticky"),
            archived: false,
            posts: vec![Self::post(v, board, cfg, true)],
        }
    }
}

impl Site for Chan4 {
    fn boards(&self, http: &Client, cfg: &SiteCfg) -> Result<Vec<Board>, String> {
        let url = cfg
            .boards_url
            .clone()
            .unwrap_or_else(|| format!("{}/boards.json", cfg.base));
        let v = parse_json(&http.get_text(&url)?)?;
        let mut out = Vec::new();
        if let Some(arr) = v.get("boards").and_then(|x| x.as_array()) {
            for b in arr {
                out.push(Board {
                    uri: s(b, "board"),
                    title: s(b, "title"),
                    category: String::new(),
                });
            }
        }
        Ok(out)
    }

    fn catalog(&self, http: &Client, cfg: &SiteCfg, board: &str) -> Result<Vec<Thread>, String> {
        let url = format!(
            "{}/{}/catalog.json",
            cfg.base.trim_end_matches('/'),
            enc_board(board)
        );
        let body = match http.get_text(&url) {
            Ok(t) => t,
            Err(e) => {
                // closed 4chan boards (gif, hc, hm, r, s, soc as of 2027-01) return 404
                // on 4chan itself
                if e.contains("HTTP 404") {
                    if let Some(ab) = &cfg.archive_base {
                        return fuuka_catalog(http, ab, board);
                    }
                }
                return Err(e);
            }
        };
        let v = parse_json(&body)?;
        let mut out = Vec::new();
        if let Some(pages) = v.as_array() {
            for page in pages {
                if let Some(threads) = page.get("threads").and_then(|x| x.as_array()) {
                    for t in threads {
                        out.push(Self::thread_from(t, board, cfg));
                    }
                }
            }
        }
        Ok(out)
    }

    fn thread(&self, http: &Client, cfg: &SiteCfg, board: &str, no: u64) -> Result<Thread, String> {
        let url = format!(
            "{}/{}/thread/{}.json",
            cfg.base.trim_end_matches('/'),
            board,
            no
        );
        let body = match http.get_text(&url) {
            Ok(t) => t,
            Err(e) => {
                if e.contains("HTTP 404") {
                    if let Some(ab) = &cfg.archive_base {
                        return match fuuka_thread(http, ab, board, no) {
                            Ok(t) => Ok(t),
                            Err(te) => {
                                // A post permalink (`/{board}/post/{post}/`) carries the post
                                // number, not its thread: resolve it through the archive API
                                // and fetch that thread instead.
                                if let Ok(tn) = fuuka_post_thread(http, ab, board, no) {
                                    if tn != no {
                                        return fuuka_thread(http, ab, board, tn);
                                    }
                                }
                                Err(te)
                            }
                        };
                    }
                }
                return Err(e);
            }
        };
        let v = parse_json(&body)?;
        let posts = v
            .get("posts")
            .and_then(|x| x.as_array())
            .ok_or_else(|| "no posts array".to_string())?;
        let mut th = Thread {
            no,
            board: board.to_string(),
            ..Default::default()
        };
        for (i, p) in posts.iter().enumerate() {
            let post = Self::post(p, board, cfg, i == 0);
            if i == 0 {
                th.subject = post.subject.clone().unwrap_or_default();
            }
            th.posts.push(post);
        }
        th.replies = th.posts.len().saturating_sub(1) as u32;
        Ok(th)
    }
}

// ---------- FoolFuuka archive (archived.moe for closed 4chan boards) ----------

fn host_base(url: &str) -> &str {
    url.trim_end_matches('/')
}

fn fuuka_bool(v: &Value, k: &str) -> bool {
    match v.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(x)) => x.as_u64().unwrap_or(0) > 0,
        Some(Value::String(x)) => x == "1" || x.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn fuuka_capcode(v: &Value) -> Option<String> {
    let c = s(v, "capcode");
    if c.is_empty() || c == "N" || c == "n" {
        None
    } else {
        Some(c)
    }
}

fn fuuka_media(v: &Value, base: &str) -> Option<FileRef> {
    let m = v.get("media")?;
    if m.is_null() {
        return None;
    }
    let thumb = opt_s(m, "thumb_link").map(|t| abs(base, &t));
    // media_link is null when the archive keeps only the preview; remote_media_link
    // is an HTML redirect page to the (long dead) 4chan CDN, so it must not be
    // used as a media source: fall back to the archived thumbnail.
    let link = opt_s(m, "media_link").map(|t| abs(base, &t));
    let src = link.or_else(|| thumb.clone())?;
    let thumb = thumb.or_else(|| Some(src.clone()));
    Some(FileRef {
        src,
        thumb,
        name: opt_s(m, "media_filename").unwrap_or_default(),
        size: n(m, "media_size"),
        w: n(m, "media_w") as u32,
        h: n(m, "media_h") as u32,
        spoiler: fuuka_bool(m, "spoiler"),
        mime: String::new(),
    })
}

fn fuuka_post(v: &Value, base: &str, op: bool) -> Post {
    let html = opt_s(v, "comment_processed")
        .or_else(|| opt_s(v, "comment"))
        .or_else(|| opt_s(v, "formatted"))
        .unwrap_or_default();
    let (text, spans, refs) = html_to_text(&html);
    let mut p = Post {
        no: n(v, "num"),
        name: s(v, "name"),
        subject: opt_s(v, "title"),
        date: fmt_unix(n(v, "timestamp") as i64),
        text,
        spans,
        refs,
        files: Vec::new(),
        op,
        capcode: fuuka_capcode(v),
    };
    if let Some(f) = fuuka_media(v, base) {
        p.files.push(f);
    }
    p
}

/// Response of `/_/api/chan/index/?board=…&page=…`: an object keyed by thread
/// number, each `{ "op": <post>, "posts": [<post>, …], "omitted": N }`.
fn parse_fuuka_catalog(txt: &str, base: &str, board: &str) -> Result<Vec<Thread>, String> {
    let v = parse_json(txt)?;
    if v.get("error").is_some() {
        let e = s(&v, "error");
        return Err(format!("archive: {}", e));
    }
    let obj = match v.as_object() {
        Some(o) => o,
        None => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for (_, entry) in obj {
        let opv = match entry.get("op").filter(|x| !x.is_null()) {
            Some(o) => o,
            None => continue,
        };
        let op = fuuka_post(opv, base, true);
        let mut posts = vec![op.clone()];
        let mut replies = n(entry, "omitted") as u32;
        if let Some(arr) = entry.get("posts").and_then(|x| x.as_array()) {
            for pv in arr {
                posts.push(fuuka_post(pv, base, false));
            }
            replies += arr.len() as u32;
        } else if let Some(map) = entry.get("posts").and_then(|x| x.as_object()) {
            for pv in map.values() {
                posts.push(fuuka_post(pv, base, false));
            }
            replies += map.len() as u32;
        }
        let no = if op.no > 0 { op.no } else { n(entry, "num") };
        out.push(Thread {
            no,
            board: board.to_string(),
            subject: op.subject.clone().unwrap_or_default(),
            replies,
            images: n(entry, "images_omitted") as u32,
            sticky: fuuka_bool(opv, "sticky"),
            archived: true,
            posts,
        });
    }
    Ok(out)
}

/// Response of `/_/api/chan/thread/?board=…&num=…`: an object keyed by the op
/// number, `{ "op": <post>, "posts": { "<num>": <post>, … } }` (posts may be a map
/// or an array depending on the FoolFuuka version).
fn parse_fuuka_thread(txt: &str, base: &str, board: &str, no: u64) -> Result<Thread, String> {
    let v = parse_json(txt)?;
    if v.get("error").is_some() {
        let e = s(&v, "error");
        return Err(format!("archive: {}", e));
    }
    let entry = v
        .get(&no.to_string())
        .or_else(|| v.as_object().and_then(|o| o.values().next()))
        .unwrap_or(&v);
    let opv = entry
        .get("op")
        .filter(|x| !x.is_null())
        .or_else(|| {
            if entry.get("num").is_some() && entry.get("op").is_none() {
                Some(entry)
            } else {
                None
            }
        })
        .ok_or_else(|| "archive: no op in thread response".to_string())?;
    let op = fuuka_post(opv, base, true);
    let mut rest: Vec<Post> = Vec::new();
    if let Some(arr) = entry.get("posts").and_then(|x| x.as_array()) {
        for pv in arr {
            rest.push(fuuka_post(pv, base, false));
        }
    } else if let Some(map) = entry.get("posts").and_then(|x| x.as_object()) {
        for pv in map.values() {
            rest.push(fuuka_post(pv, base, false));
        }
    }
    rest.sort_by_key(|p| p.no);
    let mut posts = vec![op];
    posts.extend(rest);
    let replies = posts.len().saturating_sub(1) as u32;
    Ok(Thread {
        no: if no > 0 { no } else { posts[0].no },
        board: board.to_string(),
        subject: posts[0].subject.clone().unwrap_or_default(),
        replies,
        images: 0,
        sticky: fuuka_bool(opv, "sticky"),
        archived: true,
        posts,
    })
}

fn archive_hint(base: &str, e: &str) -> String {
    let low = e.to_lowercase();
    if e.contains("403") || low.contains("just a moment") || low.contains("challenge") {
        format!(
            "{} — Cloudflare challenge on {}: open {} in Firefox (profile from firefox_profile), pass the check and press r",
            e,
            host_base(base),
            host_base(base)
        )
    } else {
        e.to_string()
    }
}

fn fuuka_catalog(http: &Client, base: &str, board: &str) -> Result<Vec<Thread>, String> {
    let mut out = Vec::new();
    for page in 1..=12u32 {
        let url = format!(
            "{}/_/api/chan/index/?board={}&page={}",
            host_base(base),
            board,
            page
        );
        let txt = match http.get_text(&url) {
            Ok(t) => t,
            Err(e) => {
                if page == 1 {
                    return Err(archive_hint(base, &e));
                }
                break;
            }
        };
        let page_threads = match parse_fuuka_catalog(&txt, base, board) {
            Ok(v) => v,
            Err(e) => {
                if page == 1 {
                    return Err(format!("{}: {}", url, e));
                }
                break;
            }
        };
        if page_threads.is_empty() {
            break;
        }
        out.extend(page_threads);
    }
    Ok(out)
}

fn fuuka_thread(http: &Client, base: &str, board: &str, no: u64) -> Result<Thread, String> {
    let url = format!(
        "{}/_/api/chan/thread/?board={}&num={}",
        host_base(base),
        board,
        no
    );
    let txt = http.get_text(&url).map_err(|e| archive_hint(base, &e))?;
    parse_fuuka_thread(&txt, base, board, no).map_err(|e| format!("{}: {}", url, e))
}

/// Response of `/_/api/chan/post/?board=…&num=…`: the post object, whose
/// `thread_num` is its thread (0 for an OP, whose thread is the post itself).
fn parse_fuuka_post_thread(txt: &str, post: u64) -> Result<u64, String> {
    let v = parse_json(txt)?;
    if v.get("error").is_some() {
        return Err(format!("archive: {}", s(&v, "error")));
    }
    let tn = n(&v, "thread_num");
    Ok(if tn > 0 { tn } else { post })
}

fn fuuka_post_thread(http: &Client, base: &str, board: &str, post: u64) -> Result<u64, String> {
    let url = format!(
        "{}/_/api/chan/post/?board={}&num={}",
        host_base(base),
        board,
        post
    );
    let txt = http.get_text(&url).map_err(|e| archive_hint(base, &e))?;
    parse_fuuka_post_thread(&txt, post).map_err(|e| format!("{}: {}", url, e))
}

// ---------- dvach (makaba) ----------

struct Dvach;

impl Dvach {
    fn file(v: &Value, base: &str) -> Option<FileRef> {
        let path = s(v, "path");
        if path.is_empty() {
            return None;
        }
        let thumb = opt_s(v, "thumbnail").map(|t| abs(base, &t));
        Some(FileRef {
            src: abs(base, &path),
            thumb,
            name: s(v, "name"),
            size: n(v, "size"),
            w: n(v, "width") as u32,
            h: n(v, "height") as u32,
            spoiler: false,
            mime: String::new(),
        })
    }

    fn post(v: &Value, base: &str, op: bool) -> Post {
        let mut p = Post {
            no: n(v, "num"),
            name: s(v, "name"),
            subject: opt_s(v, "subject"),
            date: fmt_unix(n(v, "timestamp") as i64),
            op,
            capcode: opt_s(v, "trip"),
            ..Default::default()
        };
        set_body(&mut p, &s(v, "comment"));
        if let Some(Value::Array(arr)) = v.get("files") {
            for f in arr {
                if let Some(fr) = Self::file(f, base) {
                    p.files.push(fr);
                }
            }
        }
        p
    }
}

impl Site for Dvach {
    fn boards(&self, http: &Client, cfg: &SiteCfg) -> Result<Vec<Board>, String> {
        let url = cfg
            .boards_url
            .clone()
            .unwrap_or_else(|| format!("{}/api/mobile/v2/boards", cfg.base));
        let v = parse_json(&http.get_text(&url)?)?;
        let mut out = Vec::new();
        if let Some(arr) = v.as_array() {
            for b in arr {
                out.push(Board {
                    uri: s(b, "id"),
                    title: s(b, "name"),
                    category: s(b, "category"),
                });
            }
        }
        // The mobile boards API is not exhaustive: /test/ exists as a web board
        // but is absent from the list, so keep it available for reading/posting.
        for (uri, title) in [("test", "test")] {
            if !out.iter().any(|b| b.uri == uri) {
                out.push(Board {
                    uri: uri.to_string(),
                    title: title.to_string(),
                    category: String::new(),
                });
            }
        }
        Ok(out)
    }

    fn catalog(&self, http: &Client, cfg: &SiteCfg, board: &str) -> Result<Vec<Thread>, String> {
        let url = format!(
            "{}/{}/catalog.json",
            cfg.base.trim_end_matches('/'),
            enc_board(board)
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let base = cfg.base.clone();
        let mut out = Vec::new();
        if let Some(threads) = v.get("threads").and_then(|x| x.as_array()) {
            for t in threads {
                let op = Self::post(t, &base, true);
                out.push(Thread {
                    no: n(t, "num"),
                    board: board.to_string(),
                    subject: op.subject.clone().unwrap_or_default(),
                    replies: n(t, "posts_count").saturating_sub(1) as u32,
                    images: n(t, "files_count") as u32,
                    sticky: truthy(t, "sticky"),
                    archived: false,
                    posts: vec![op],
                });
            }
        }
        Ok(out)
    }

    fn thread(&self, http: &Client, cfg: &SiteCfg, board: &str, no: u64) -> Result<Thread, String> {
        let url = format!(
            "{}/{}/res/{}.json",
            cfg.base.trim_end_matches('/'),
            board,
            no
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let base = cfg.base.clone();
        let posts = v
            .get("threads")
            .and_then(|x| x.as_array())
            .and_then(|a| a.first())
            .and_then(|t| t.get("posts"))
            .and_then(|x| x.as_array())
            .ok_or_else(|| "no threads[0].posts".to_string())?;
        let mut th = Thread {
            no,
            board: board.to_string(),
            ..Default::default()
        };
        for (i, p) in posts.iter().enumerate() {
            let post = Self::post(p, &base, i == 0);
            if i == 0 {
                th.subject = post.subject.clone().unwrap_or_default();
            }
            th.posts.push(post);
        }
        th.replies = th.posts.len().saturating_sub(1) as u32;
        Ok(th)
    }
}

// ---------- vichan A (lainchan, leftypol) ----------

/// Percent-encode a board code for URL paths (lainchan uses Greek board codes).
/// Already percent-encoded codes (from web links) are kept as they are.
fn enc_board(code: &str) -> String {
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(bytes.len() + 8);
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push((bytes[i + 1] as char).to_ascii_uppercase());
            out.push((bytes[i + 2] as char).to_ascii_uppercase());
            i += 3;
            continue;
        }
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
        i += 1;
    }
    out
}

/// lainchan has a /test/ board that the front page does not link; add it to
/// the scraped board list like the dvach mobile API workaround.
fn with_lainchan_test(mut out: Vec<Board>, cfg: &SiteCfg) -> Vec<Board> {
    if cfg.base.to_ascii_lowercase().contains("lainchan") && !out.iter().any(|b| b.uri == "test") {
        out.push(Board {
            uri: "test".into(),
            title: "test".into(),
            category: String::new(),
        });
    }
    out
}

struct VichanA;

impl VichanA {
    fn file_from_fields(v: &Value, base: &str, board: &str) -> Option<FileRef> {
        // leftypol style: files[] with ready-made paths
        let fp = s(v, "file_path");
        if !fp.is_empty() {
            let tp = opt_s(v, "thumb_path");
            return Some(FileRef {
                src: abs(base, &fp),
                thumb: tp.map(|t| abs(base, &t)),
                name: s(v, "filename"),
                size: n(v, "fsize"),
                w: n(v, "w") as u32,
                h: n(v, "h") as u32,
                spoiler: truthy(v, "spoiler"),
                mime: s(v, "mime"),
            });
        }
        // classic style: tim/ext inline
        let tim = s(v, "tim");
        if tim.is_empty() {
            return None;
        }
        let ext = s(v, "ext");
        let b = base.trim_end_matches('/');
        let bc = enc_board(board);
        Some(FileRef {
            src: format!("{}/{}/src/{}{}", b, bc, tim, ext),
            thumb: Some(format!("{}/{}/thumb/{}.png", b, bc, tim)),
            name: s(v, "filename"),
            size: n(v, "fsize"),
            w: n(v, "w") as u32,
            h: n(v, "h") as u32,
            spoiler: false,
            mime: String::new(),
        })
    }

    fn files_of(v: &Value, base: &str, board: &str) -> Vec<FileRef> {
        let mut out = Vec::new();
        if let Some(Value::Array(arr)) = v.get("files") {
            for f in arr {
                if let Some(fr) = Self::file_from_fields(f, base, board) {
                    out.push(fr);
                }
            }
        }
        if out.is_empty() {
            if let Some(fr) = Self::file_from_fields(v, base, board) {
                out.push(fr);
            }
        }
        if let Some(Value::Array(arr)) = v.get("extra_files") {
            for f in arr {
                if let Some(fr) = Self::file_from_fields(f, base, board) {
                    out.push(fr);
                }
            }
        }
        out
    }

    fn post(v: &Value, cfg: &SiteCfg, board: &str, op: bool) -> Post {
        let base = cfg.base.clone();
        let mut p = Post {
            no: n(v, "no"),
            name: s(v, "name"),
            subject: opt_s(v, "sub"),
            date: fmt_unix(n(v, "time") as i64),
            op,
            capcode: opt_s(v, "capcode"),
            ..Default::default()
        };
        set_body(&mut p, &s(v, "com"));
        p.files = Self::files_of(v, &base, board);
        p
    }
}

impl Site for VichanA {
    fn boards(&self, http: &Client, cfg: &SiteCfg) -> Result<Vec<Board>, String> {
        let url = cfg
            .boards_url
            .clone()
            .unwrap_or_else(|| format!("{}/", cfg.base.trim_end_matches('/')));
        let html = http.get_text(&url)?;
        let boards = parse_boards(&html)
            .into_iter()
            .map(|(uri, title)| Board {
                uri,
                title,
                category: String::new(),
            })
            .collect();
        Ok(with_lainchan_test(boards, cfg))
    }

    fn catalog(&self, http: &Client, cfg: &SiteCfg, board: &str) -> Result<Vec<Thread>, String> {
        let url = format!(
            "{}/{}/catalog.json",
            cfg.base.trim_end_matches('/'),
            enc_board(board)
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let mut out = Vec::new();
        if let Some(pages) = v.as_array() {
            for page in pages {
                if let Some(threads) = page.get("threads").and_then(|x| x.as_array()) {
                    for t in threads {
                        let ops = Self::post(t, cfg, board, true);
                        out.push(Thread {
                            no: n(t, "no"),
                            board: board.to_string(),
                            subject: s(t, "sub"),
                            replies: n(t, "replies") as u32,
                            images: n(t, "images") as u32,
                            sticky: truthy(t, "sticky"),
                            archived: false,
                            posts: vec![ops],
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    fn thread(&self, http: &Client, cfg: &SiteCfg, board: &str, no: u64) -> Result<Thread, String> {
        let url = format!(
            "{}/{}/res/{}.json",
            cfg.base.trim_end_matches('/'),
            enc_board(board),
            no
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let posts = v
            .get("posts")
            .and_then(|x| x.as_array())
            .ok_or_else(|| "no posts array".to_string())?;
        let mut th = Thread {
            no,
            board: board.to_string(),
            ..Default::default()
        };
        for (i, p) in posts.iter().enumerate() {
            let post = Self::post(p, cfg, board, i == 0);
            if i == 0 {
                th.subject = post.subject.clone().unwrap_or_default();
            }
            th.posts.push(post);
        }
        th.replies = th.posts.len().saturating_sub(1) as u32;
        Ok(th)
    }
}

// ---------- vichan B (endchan, kohlchan) ----------

struct VichanB;

impl VichanB {
    fn file(v: &Value, base: &str) -> Option<FileRef> {
        let path = s(v, "path");
        if path.is_empty() {
            return None;
        }
        Some(FileRef {
            src: abs(base, &path),
            thumb: opt_s(v, "thumb").map(|t| abs(base, &t)),
            name: opt_s(v, "originalName").unwrap_or_default(),
            size: n(v, "size"),
            w: n(v, "width") as u32,
            h: n(v, "height") as u32,
            spoiler: false,
            mime: s(v, "mime"),
        })
    }

    fn post(v: &Value, base: &str, op: bool) -> Post {
        let mut p = Post {
            no: n(v, "postId"),
            name: s(v, "name"),
            subject: opt_s(v, "subject"),
            date: fmt_iso(&s(v, "creation")),
            op,
            capcode: opt_s(v, "signedRole"),
            ..Default::default()
        };
        set_body(&mut p, &s(v, "message"));
        if let Some(Value::Array(arr)) = v.get("files") {
            for f in arr {
                if let Some(fr) = Self::file(f, base) {
                    p.files.push(fr);
                }
            }
        }
        p
    }
}

impl Site for VichanB {
    fn boards(&self, http: &Client, cfg: &SiteCfg) -> Result<Vec<Board>, String> {
        let url = cfg
            .boards_url
            .clone()
            .unwrap_or_else(|| format!("{}/", cfg.base.trim_end_matches('/')));
        let html = http.get_text(&url)?;
        let boards = parse_boards(&html)
            .into_iter()
            .map(|(uri, title)| Board {
                uri,
                title,
                category: String::new(),
            })
            .collect();
        Ok(with_lainchan_test(boards, cfg))
    }

    fn catalog(&self, http: &Client, cfg: &SiteCfg, board: &str) -> Result<Vec<Thread>, String> {
        let url = format!(
            "{}/{}/catalog.json",
            cfg.base.trim_end_matches('/'),
            enc_board(board)
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let base = cfg.base.clone();
        let mut out = Vec::new();
        if let Some(threads) = v.as_array() {
            for t in threads {
                let mut p = Post {
                    no: n(t, "threadId"),
                    subject: opt_s(t, "subject"),
                    date: fmt_iso(&s(t, "creation")),
                    op: true,
                    ..Default::default()
                };
                set_body(&mut p, &s(t, "message"));
                if let Some(Value::Array(arr)) = t.get("files") {
                    for f in arr {
                        if let Some(fr) = Self::file(f, &base) {
                            p.files.push(fr);
                        }
                    }
                }
                out.push(Thread {
                    no: n(t, "threadId"),
                    board: board.to_string(),
                    subject: s(t, "subject"),
                    replies: n(t, "postCount").saturating_sub(1) as u32,
                    images: n(t, "fileCount") as u32,
                    sticky: truthy(t, "pinned"),
                    archived: false,
                    posts: vec![p],
                });
            }
        }
        Ok(out)
    }

    fn thread(&self, http: &Client, cfg: &SiteCfg, board: &str, no: u64) -> Result<Thread, String> {
        let url = format!(
            "{}/{}/res/{}.json",
            cfg.base.trim_end_matches('/'),
            board,
            no
        );
        let v = parse_json(&http.get_text(&url)?)?;
        let base = cfg.base.clone();
        let posts = v
            .get("posts")
            .and_then(|x| x.as_array())
            .ok_or_else(|| "no posts array".to_string())?;
        let mut th = Thread {
            no,
            board: board.to_string(),
            ..Default::default()
        };
        for (i, p) in posts.iter().enumerate() {
            let post = Self::post(p, &base, i == 0);
            if i == 0 {
                th.subject = post.subject.clone().unwrap_or_default();
            }
            th.posts.push(post);
        }
        th.replies = th.posts.len().saturating_sub(1) as u32;
        Ok(th)
    }
}

/// Default FoolFuuka archive when the site config does not name one.
const DEFAULT_ARCHIVE: &str = "https://archived.moe";
/// Human web host of 4chan (the API host in `SiteCfg::base` is `a.4cdn.org`).
const CHAN4_WEB: &str = "https://boards.4chan.org";

fn archive_base(cfg: &SiteCfg) -> String {
    cfg.archive_base
        .clone()
        .unwrap_or_else(|| DEFAULT_ARCHIVE.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Canonical web page of a thread: what `y` puts in the clipboard.
///
/// * chan4 — `https://boards.4chan.org/{board}/thread/{no}`; a thread that came
///   from the archive fallback links to `{archive_base}/{board}/thread/{no}/`.
/// * dvach, vichan — `{base}/{board}/res/{no}.html`.
pub fn thread_url(cfg: &SiteCfg, board: &str, no: u64, archived: bool) -> String {
    match cfg.kind.as_str() {
        "chan4" if archived => format!("{}/{}/thread/{}/", archive_base(cfg), board, no),
        "chan4" => format!("{}/{}/thread/{}", CHAN4_WEB, board, no),
        _ => format!(
            "{}/{}/res/{}.html",
            cfg.base.trim_end_matches('/'),
            board,
            no
        ),
    }
}

/// Canonical web page of one post inside its thread (direct post link).
///
/// * chan4 — `...#p{post}`; archived threads use the FoolFuuka post permalink
///   `{archive_base}/{board}/post/{post}/`.
/// * dvach — `...#{post}` (makaba anchor).
/// * vichan — `...#q{post}` (Tinyboard/vichan anchor).
pub fn post_url(cfg: &SiteCfg, board: &str, no: u64, post: u64, archived: bool) -> String {
    match cfg.kind.as_str() {
        "chan4" if archived => format!("{}/{}/post/{}/", archive_base(cfg), board, post),
        "chan4" => format!("{}/{}/thread/{}#p{}", CHAN4_WEB, board, no, post),
        "dvach" => format!(
            "{}/{}/res/{}.html#{}",
            cfg.base.trim_end_matches('/'),
            board,
            no,
            post
        ),
        _ => format!(
            "{}/{}/res/{}.html#q{}",
            cfg.base.trim_end_matches('/'),
            board,
            no,
            post
        ),
    }
}

// ---------- opening a thread from a web link ----------

/// A thread (and optionally one post in it) parsed out of a web link.
/// `thread == 0` means the link is an archive post permalink
/// (`/{board}/post/{post}/`): the post number stands in for the thread and the
/// adapter resolves the real thread through the archive API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadLink {
    pub site: String,
    pub board: String,
    pub thread: u64,
    pub post: Option<u64>,
}

fn host_of_url(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase()
}

fn is_chan4_host(host: &str) -> bool {
    host == "4chan.org"
        || host == "boards.4chan.org"
        || host == "boards.4channel.org"
        || host == "4channel.org"
        || host == "4cdn.org"
        || host.ends_with(".4chan.org")
        || host.ends_with(".4channel.org")
        || host.ends_with(".4cdn.org")
}

fn is_dvach_host(host: &str) -> bool {
    ["2ch.su", "2ch.org"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn pick_site<F>(cfg: &Config, preferred: &str, pred: F) -> Option<String>
where
    F: Fn(&SiteCfg) -> bool,
{
    if let Some(sc) = cfg.site_cfg(preferred) {
        if pred(sc) {
            return Some(preferred.to_string());
        }
    }
    cfg.sites
        .iter()
        .find(|(_, sc)| pred(sc))
        .map(|(n, _)| n.clone())
}

/// Split an input link into (host, path segments, fragment). Accepts links with
/// or without a scheme (`https://2ch.su/b/res/1.html`, `2ch.su/b/res/1.html`).
fn split_link(raw: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    {
        s = rest;
    } else if s.contains("://") {
        return None;
    }
    if s.starts_with('/') {
        return None;
    }
    let (before_frag, frag) = match s.split_once('#') {
        Some((a, b)) => (a, Some(b.to_string())),
        None => (s, None),
    };
    let (hostport, pathq) = match before_frag.find('/') {
        Some(i) => (&before_frag[..i], &before_frag[i..]),
        None => (before_frag, ""),
    };
    let path = pathq.split('?').next().unwrap_or("");
    let host = hostport
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    if !host.contains('.') {
        return None;
    }
    let segs: Vec<String> = path
        .split('/')
        .filter(|x| !x.is_empty())
        .map(|x| x.to_string())
        .collect();
    Some((host, segs, frag))
}

fn digits_prefix(s: &str) -> u64 {
    let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    d.parse().unwrap_or(0)
}

fn valid_board(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 30
        && b.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '%'))
}

/// Parse a thread/post link into the site, board, thread and (optional) post it
/// points at. Understands the links `y` copies plus their web variants:
/// `boards.4chan.org/{b}/thread/{n}[#p{p}]`, `{archive}/{b}/thread/{n}/`,
/// `{archive}/{b}/post/{p}/`, `2ch.su/{b}/res/{n}.html[#{p}]` (also `2ch.org`),
/// `{base}/{b}/res/{n}.html[#q{p}]` and `{base}/{b}/thread/{n}.html`.
pub fn parse_link(cfg: &Config, raw: &str) -> Option<ThreadLink> {
    let (host, segs, frag) = split_link(raw)?;

    // Which configured site owns this host, and is it that site's archive?
    let mut site: Option<String> = None;
    let mut archived = false;
    for (name, sc) in &cfg.sites {
        let base_h = host_of_url(&sc.base);
        let cdn_h = sc.cdn.as_deref().map(host_of_url).unwrap_or_default();
        if host == base_h || (!cdn_h.is_empty() && host == cdn_h) {
            site = Some(name.clone());
            break;
        }
        let arch_h = sc
            .archive_base
            .as_deref()
            .map(host_of_url)
            .unwrap_or_default();
        if !arch_h.is_empty() && host == arch_h {
            site = Some(name.clone());
            archived = true;
            break;
        }
    }
    if site.is_none() && is_chan4_host(&host) {
        site = pick_site(cfg, "4chan", |sc| sc.kind == "chan4");
    }
    if site.is_none() && (host == "archived.moe" || host.ends_with(".archived.moe")) {
        site = pick_site(cfg, "4chan", |sc| sc.kind == "chan4");
        archived = true;
    }
    if site.is_none() && is_dvach_host(&host) {
        site = pick_site(cfg, "dvach", |sc| sc.kind == "dvach");
    }
    let site = site?;

    // /{board}/thread/{n}, /{board}/res/{n}.html and (archive) /{board}/post/{p}/
    let mut board = String::new();
    let mut thread = 0u64;
    let mut post: Option<u64> = None;
    for i in 1..segs.len().saturating_sub(1) {
        let kind = segs[i].as_str();
        match kind {
            "thread" | "res" => {
                let n = digits_prefix(
                    segs[i + 1]
                        .trim_end_matches(".html")
                        .trim_end_matches(".json"),
                );
                if n > 0 {
                    board = segs[i - 1].to_ascii_lowercase();
                    thread = n;
                    break;
                }
            }
            "post" if archived => {
                let n = digits_prefix(&segs[i + 1]);
                if n > 0 {
                    board = segs[i - 1].to_ascii_lowercase();
                    post = Some(n);
                    break;
                }
            }
            _ => {}
        }
    }
    if !valid_board(&board) {
        return None;
    }
    if thread == 0 && post.is_none() {
        return None;
    }
    if post.is_none() {
        if let Some(f) = frag {
            let f = f.trim_start_matches(['p', 'q']);
            let n = digits_prefix(f);
            if n > 0 {
                post = Some(n);
            }
        }
    }
    Some(ThreadLink {
        site,
        board,
        thread,
        post,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chan4_catalog() {
        let raw = r#"[
          {"page":0,"threads":[{"no":100,"sub":"hi","com":"<b>hello</b><br>>>101","name":"Anon","time":1700000000,"replies":5,"images":2,"tim":123,"ext":".png","filename":"a","fsize":100,"w":10,"h":20,"tn_w":5,"tn_h":10,"md5":"x"}]}
        ]"#;
        let cfg = SiteCfg {
            base: "https://a.4cdn.org".into(),
            cdn: Some("https://i.4cdn.org".into()),
            kind: "chan4".into(),
            need_cookie: false,
            need_proxy: false,
            boards_url: None,
            archive_base: None,
        };
        let v = parse_json(raw).unwrap();
        let t = Chan4::thread_from(&v.as_array().unwrap()[0]["threads"][0], "b", &cfg);
        assert_eq!(t.no, 100);
        assert_eq!(t.posts[0].text, "hello\n>>101");
        assert_eq!(t.posts[0].files[0].src, "https://i.4cdn.org/b/123.png");
        assert_eq!(t.posts[0].refs, vec![101]);
    }

    #[test]
    fn dvach_thread() {
        let raw = r#"{"threads":[{"posts":[
            {"num":1,"comment":"<p>op <br>text</p>","timestamp":1700000000,"files":[{"name":"a.png","path":"/b/src/1/a.png","thumbnail":"/b/thumb/1/as.jpg","size":5,"width":3,"height":4}]},
            {"num":2,"comment":"&gt;&gt;1","timestamp":1700000100}
        ]}]}"#;
        let cfg = SiteCfg {
            base: "https://2ch.su".into(),
            cdn: None,
            kind: "dvach".into(),
            need_cookie: false,
            need_proxy: false,
            boards_url: None,
            archive_base: None,
        };
        let v = parse_json(raw).unwrap();
        let posts = v["threads"][0]["posts"].as_array().unwrap();
        let p0 = Dvach::post(&posts[0], &cfg.base, true);
        assert_eq!(p0.no, 1);
        assert_eq!(p0.text, "op\ntext");
        assert_eq!(p0.files[0].src, "https://2ch.su/b/src/1/a.png");
        assert_eq!(
            p0.files[0].thumb.as_deref(),
            Some("https://2ch.su/b/thumb/1/as.jpg")
        );
        let p1 = Dvach::post(&posts[1], &cfg.base, false);
        assert_eq!(p1.refs, vec![1]);
    }

    #[test]
    fn vichan_a_leftypol_files() {
        let raw = r#"{"posts":[{"no":5,"com":"<span class=\"quote\">&gt;quote</span>","time":1700000000,"files":[{"file_path":"/games/src/1-0.jpg","thumb_path":"/games/thumb/1-0.webp","fsize":7,"w":2,"h":3,"spoiler":false,"filename":"1-0"}]}]}"#;
        let cfg = SiteCfg {
            base: "https://leftypol.org".into(),
            cdn: None,
            kind: "vichan_a".into(),
            need_cookie: true,
            need_proxy: true,
            boards_url: None,
            archive_base: None,
        };
        let v = parse_json(raw).unwrap();
        let p = VichanA::post(&v["posts"][0], &cfg, "games", true);
        assert_eq!(p.files[0].src, "https://leftypol.org/games/src/1-0.jpg");
        assert_eq!(
            p.files[0].thumb.as_deref(),
            Some("https://leftypol.org/games/thumb/1-0.webp")
        );
        assert!(p.text.contains(">quote"));
    }

    #[test]
    fn lainchan_boards_include_test_board() {
        let cfg = SiteCfg {
            base: "https://lainchan.org".into(),
            cdn: None,
            kind: "vichan_a".into(),
            need_cookie: false,
            need_proxy: false,
            boards_url: None,
            archive_base: None,
        };
        let boards = with_lainchan_test(Vec::new(), &cfg);
        assert_eq!(boards.len(), 1);
        assert_eq!(boards[0].uri, "test");
        // a list that already has /test/ is not duplicated
        let boards = with_lainchan_test(boards, &cfg);
        assert_eq!(boards.len(), 1);
        // leftypol (or any other vichan) gets nothing added
        let other = SiteCfg {
            base: "https://leftypol.org".into(),
            ..cfg
        };
        assert!(with_lainchan_test(Vec::new(), &other).is_empty());
    }

    #[test]
    fn vichan_a_lainchan_extra_files_and_greek_board() {
        let raw = r#"{"posts":[{"no":45487,"com":"op","time":1700000000,
            "tim":"1798742418033-0","ext":".png","filename":"first","fsize":10,"w":3,"h":4,
            "extra_files":[
                {"tim":"1798742418033-1","ext":".png","filename":"second","fsize":20,"w":5,"h":6},
                {"tim":"1798742418033-2","ext":".jpg","filename":"third","fsize":30,"w":7,"h":8}
            ]}]}"#;
        let cfg = SiteCfg {
            base: "https://lainchan.org".into(),
            cdn: None,
            kind: "vichan_a".into(),
            need_cookie: false,
            need_proxy: false,
            boards_url: None,
            archive_base: None,
        };
        let v = parse_json(raw).unwrap();
        let p = VichanA::post(&v["posts"][0], &cfg, "λ", true);
        assert_eq!(p.files.len(), 3);
        assert_eq!(p.files[0].name, "first");
        assert_eq!(
            p.files[0].thumb.as_deref(),
            Some("https://lainchan.org/%CE%BB/thumb/1798742418033-0.png")
        );
        assert_eq!(p.files[1].name, "second");
        assert_eq!(p.files[2].name, "third");
        // percent-encoded links from a CLI URL must not be double-encoded
        let p2 = VichanA::post(&v["posts"][0], &cfg, "%CE%BB", true);
        assert_eq!(p2.files[0].thumb, p.files[0].thumb);
    }

    #[test]
    fn vichan_b_post() {
        let raw = r#"{"posts":[{"postId":42,"name":"Bernd","message":"<b>hello</b>","creation":"2026-12-25T07:09:25.244Z","files":[{"originalName":"x.mp4","path":"/.media/abc.mp4","thumb":"/.media/t_abc","mime":"video/mp4","size":10,"width":6,"height":4}]}]}"#;
        let v = parse_json(raw).unwrap();
        let p = VichanB::post(&v["posts"][0], "https://kohlchan.net", true);
        assert_eq!(p.no, 42);
        assert_eq!(p.date, "2026-12-25 07:09");
        assert_eq!(p.files[0].src, "https://kohlchan.net/.media/abc.mp4");
        assert_eq!(
            p.files[0].thumb.as_deref(),
            Some("https://kohlchan.net/.media/t_abc")
        );
    }
    #[test]
    fn fuuka_catalog_parsing() {
        let raw = r#"{
            "101": {
                "op": {"num":101,"title":"webm thread","comment_processed":"<p>op text</p>","timestamp":1700000000,"sticky":false,
                       "media":{"media_link":"/gif/image/0001/01/abcdef.webm","thumb_link":"/gif/thumb/0001/01/abcdef.jpg","media_filename":"clip.webm","media_size":123,"media_w":640,"media_h":360,"spoiler":false}},
                "posts": [
                    {"num":102,"comment":"&gt;&gt;101 reply","timestamp":1700000100,"media":null}
                ],
                "omitted": 7,
                "images_omitted": 2
            }
        }"#;
        let ths = parse_fuuka_catalog(raw, "https://archived.moe", "gif").unwrap();
        assert_eq!(ths.len(), 1);
        let t = &ths[0];
        assert_eq!(t.no, 101);
        assert_eq!(t.subject, "webm thread");
        assert_eq!(t.replies, 8);
        assert_eq!(t.posts.len(), 2);
        assert_eq!(t.posts[0].text, "op text");
        assert_eq!(t.posts[1].refs, vec![101]);
        let f = &t.posts[0].files[0];
        assert_eq!(f.src, "https://archived.moe/gif/image/0001/01/abcdef.webm");
        assert_eq!(
            f.thumb.as_deref(),
            Some("https://archived.moe/gif/thumb/0001/01/abcdef.jpg")
        );
        assert_eq!(f.name, "clip.webm");
        assert_eq!(f.w, 640);
    }

    #[test]
    fn fuuka_thread_parsing() {
        let raw = r#"{
            "202": {
                "op": {"num":202,"title":null,"name":"Anonymous","trip":"!!abc","comment":"<p>hello</p>","timestamp":1700000200,"capcode":"N","media":null},
                "posts": {
                    "204": {"num":204,"name":"Bob","comment":"second","timestamp":1700000300,"media":null},
                    "203": {"num":203,"comment":"first","timestamp":1700000250,
                            "media":{"media_link":null,"thumb_link":"/gif/thumb/0002/02/t.jpg","media_filename":"pic.gif","media_size":9,"media_w":10,"media_h":20,"spoiler":true}}
                }
            }
        }"#;
        let th = parse_fuuka_thread(raw, "https://archived.moe", "gif", 202).unwrap();
        assert_eq!(th.no, 202);
        assert_eq!(th.posts.len(), 3);
        assert_eq!(th.posts[1].no, 203);
        assert_eq!(th.posts[2].no, 204);
        let f = &th.posts[1].files[0];
        assert_eq!(f.src, "https://archived.moe/gif/thumb/0002/02/t.jpg");
        assert!(f.spoiler);
        assert_eq!(th.posts[0].capcode, None);
    }

    #[test]
    fn fuuka_error_body() {
        let raw = r#"{"error":"Thread not found."}"#;
        let e = parse_fuuka_thread(raw, "https://archived.moe", "gif", 1).unwrap_err();
        assert!(e.contains("Thread not found"));
    }

    #[test]
    fn web_links_per_site() {
        let chan4 = SiteCfg {
            base: "https://a.4cdn.org".into(),
            kind: "chan4".into(),
            archive_base: Some("https://archived.moe".into()),
            ..Default::default()
        };
        assert_eq!(
            super::thread_url(&chan4, "a", 293162593, false),
            "https://boards.4chan.org/a/thread/293162593"
        );
        assert_eq!(
            super::post_url(&chan4, "a", 293162593, 293162646, false),
            "https://boards.4chan.org/a/thread/293162593#p293162646"
        );
        // a closed board thread comes from the archive
        assert_eq!(
            super::thread_url(&chan4, "gif", 202, true),
            "https://archived.moe/gif/thread/202/"
        );
        assert_eq!(
            super::post_url(&chan4, "gif", 202, 204, true),
            "https://archived.moe/gif/post/204/"
        );
        let dvach = SiteCfg {
            base: "https://2ch.su".into(),
            kind: "dvach".into(),
            ..Default::default()
        };
        assert_eq!(
            super::thread_url(&dvach, "b", 339542352, false),
            "https://2ch.su/b/res/339542352.html"
        );
        assert_eq!(
            super::post_url(&dvach, "b", 339542352, 339543928, false),
            "https://2ch.su/b/res/339542352.html#339543928"
        );
        let vichan = SiteCfg {
            base: "https://leftypol.org".into(),
            kind: "vichan_a".into(),
            ..Default::default()
        };
        assert_eq!(
            super::thread_url(&vichan, "games", 5, false),
            "https://leftypol.org/games/res/5.html"
        );
        assert_eq!(
            super::post_url(&vichan, "games", 5, 7, false),
            "https://leftypol.org/games/res/5.html#q7"
        );
    }

    #[test]
    fn links_open_threads_and_posts() {
        let cfg = Config::default();
        let l = parse_link(&cfg, "https://2ch.su/b/res/339543934.html").unwrap();
        assert_eq!(l.site, "dvach");
        assert_eq!(l.board, "b");
        assert_eq!(l.thread, 339543934);
        assert_eq!(l.post, None);

        let l = parse_link(&cfg, "https://2ch.su/b/res/339543934.html#339544043").unwrap();
        assert_eq!((l.thread, l.post), (339543934, Some(339544043)));

        let l = parse_link(&cfg, "2ch.su/b/res/339543934.html").unwrap();
        assert_eq!((l.site.as_str(), l.thread), ("dvach", 339543934));

        let l = parse_link(&cfg, "https://2ch.org/b/res/339543934.html#339544043").unwrap();
        assert_eq!(
            (l.site.as_str(), l.thread, l.post),
            ("dvach", 339543934, Some(339544043))
        );

        let l = parse_link(&cfg, "https://boards.4chan.org/a/thread/6288927").unwrap();
        assert_eq!(l.site, "4chan");
        assert_eq!(l.board, "a");
        assert_eq!((l.thread, l.post), (6288927, None));

        let l = parse_link(&cfg, "https://boards.4chan.org/a/thread/6288927#p6289999").unwrap();
        assert_eq!((l.thread, l.post), (6288927, Some(6289999)));

        let l = parse_link(&cfg, "https://boards.4channel.org/wsg/thread/42/").unwrap();
        assert_eq!(
            (l.site.as_str(), l.board.as_str(), l.thread),
            ("4chan", "wsg", 42)
        );

        // archive: thread link and post permalink (post stands in for the thread)
        let l = parse_link(&cfg, "https://archived.moe/gif/thread/31626732/").unwrap();
        assert_eq!(
            (l.site.as_str(), l.board.as_str(), l.thread),
            ("4chan", "gif", 31626732)
        );
        let l = parse_link(&cfg, "https://archived.moe/gif/post/31626732/").unwrap();
        assert_eq!((l.site.as_str(), l.board.as_str()), ("4chan", "gif"));
        assert_eq!((l.thread, l.post), (0, Some(31626732)));

        // vichan
        let l = parse_link(&cfg, "https://lainchan.org/g/res/123.html#q456").unwrap();
        assert_eq!((l.site.as_str(), l.board.as_str()), ("lainchan", "g"));
        assert_eq!((l.thread, l.post), (123, Some(456)));
        // lainchan Greek board codes, raw and percent-encoded
        let l = parse_link(&cfg, "https://lainchan.org/%CE%BB/res/45487.html").unwrap();
        assert_eq!((l.site.as_str(), l.thread), ("lainchan", 45487));
        assert_eq!(enc_board(&l.board), "%CE%BB");
        let l = parse_link(&cfg, "https://lainchan.org/λ/res/1.html").unwrap();
        assert_eq!((l.site.as_str(), l.thread), ("lainchan", 1));
        assert_eq!(enc_board(&l.board), "%CE%BB");

        assert!(parse_link(&cfg, "https://example.com/a/thread/1").is_none());
        assert!(parse_link(&cfg, "not a link").is_none());
        assert!(parse_link(&cfg, "https://2ch.su/b/").is_none());
    }

    #[test]
    fn post_api_resolves_its_thread() {
        assert_eq!(
            parse_fuuka_post_thread(r#"{"num":31626732,"thread_num":31626000}"#, 31626732).unwrap(),
            31626000
        );
        // an OP has thread_num 0: its thread is the post itself
        assert_eq!(
            parse_fuuka_post_thread(r#"{"num":31626000,"thread_num":0}"#, 31626000).unwrap(),
            31626000
        );
        assert!(parse_fuuka_post_thread(r#"{"error":"Post not found."}"#, 1).is_err());
    }
}
