mod config;
mod cookies;
mod htmltext;
mod http;
mod i18n;
mod model;
mod net;
mod posting;
mod sites;
mod theme;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use sdl3::event::Event;
use sdl3::image::LoadTexture;
use sdl3::keyboard::{Keycode, Mod};
use sdl3::mouse::MouseButton;
use sdl3::pixels::Color;
use sdl3::rect::Rect;
use sdl3::render::{BlendMode, FRect, Texture, TextureCreator, WindowCanvas};
use sdl3::ttf;

use config::Config;
use i18n::{tf, tr, Lang};
use model::{Board, FileRef, Post, Span, SpanKind, Thread};
use net::{Cmd, Ev};
use theme::Theme;

const HEADER_H: f32 = 30.0;
const FOOTER_H: f32 = 28.0;
const BOARD_ROW: f32 = 26.0;
const SITE_ROW: f32 = 38.0;
const CAT_ROW: f32 = 104.0;
const THUMB_H: f32 = 150.0;

// ---------- colors ----------

fn col(hex: u32) -> Color {
    let (r, g, b) = theme::rgb(hex);
    Color::RGB(r, g, b)
}
fn col_a(hex: u32, a: u8) -> Color {
    let (r, g, b) = theme::rgb(hex);
    Color::RGBA(r, g, b, a)
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (ar, ag, ab) = theme::rgb(a);
    let (br, bg, bb) = theme::rgb(b);
    let m = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t) as u32;
    (m(ar, br) << 16) | (m(ag, bg) << 8) | m(ab, bb)
}

// ---------- text pool ----------

struct Slot {
    text: ttf::Text,
    last: String,
    color: u32,
    wrap: i32,
    font_key: usize,
}

#[derive(Default)]
struct Pool {
    slots: Vec<Slot>,
    cur: usize,
}

impl Pool {
    fn begin(&mut self) {
        self.cur = 0;
    }
    /// Draw one line/paragraph of text, reusing a pooled TTF_Text. Returns (w, h).
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        engine: &ttf::TextEngine,
        font: &ttf::Font,
        s: &str,
        x: f32,
        y: f32,
        color: u32,
        wrap: i32,
    ) -> (u32, u32) {
        let font_key = font as *const ttf::Font as usize;
        if self.cur >= self.slots.len() {
            if let Ok(text) = engine.create_text(font, " ") {
                self.slots.push(Slot {
                    text,
                    last: String::new(),
                    color: 0,
                    wrap: -1,
                    font_key,
                });
            } else {
                return (0, 0);
            }
        }
        let idx = self.cur;
        self.cur += 1;
        let slot = &mut self.slots[idx];
        if slot.font_key != font_key {
            let _ = slot.text.set_font(font);
            slot.font_key = font_key;
            slot.last.clear();
        }
        if slot.last != s {
            let _ = slot.text.set_text(s);
            slot.last.clear();
            slot.last.push_str(s);
        }
        if slot.color != color {
            let _ = slot.text.set_color(col(color));
            slot.color = color;
        }
        if slot.wrap != wrap {
            let _ = slot.text.set_wrap_width(wrap);
            slot.wrap = wrap;
        }
        let size = slot.text.size();
        // SDL_ttf positions text at fractional coordinates badly: small glyphs
        // (Iosevka at 13 px) come out jagged/clipped when y is x.5, so snap to
        // whole pixels.
        let _ = slot.text.draw(x.round(), y.round());
        size
    }
}

struct Fonts {
    small: ttf::Font<'static>,
    body: ttf::Font<'static>,
    bold: ttf::Font<'static>,
    /// Fallback fonts attached to the three UI fonts (must outlive them).
    fallback: Vec<ttf::Font<'static>>,
    /// Colour emoji font (used for language flags); None when fontconfig has none.
    emoji: Option<ttf::Font<'static>>,
}

// ---------- thread view ----------

struct PostSlot {
    layout: BodyLayout,
    body_h: f32,
}

struct ThreadView {
    no: u64,
    board: String,
    width: i32,
    theme: usize,
    slots: Vec<PostSlot>,
    metas: Vec<String>,
    ys: Vec<f32>,
    hs: Vec<f32>,
    total: f32,
}

#[derive(Clone)]
struct ViewItem {
    url: String,
    name: String,
    meta: String,
    /// poster/thumbnail url shown while a video is not playing yet
    thumb: String,
    /// true for video files: they are downloaded to the cache and played by mpv
    video: bool,
}

/// State of a downloaded media file (video) in the on-disk cache.
#[derive(Clone)]
enum FileState {
    Running { got: u64, total: Option<u64> },
    Ready,
    Failed(String),
}

struct Viewer {
    items: Vec<ViewItem>,
    idx: usize,
}

/// What an attachment-picker / post-modal entry opens.
#[derive(Clone, Debug, PartialEq)]
enum AttachTarget {
    /// A file of the post: index in the thread-wide viewer list (what
    /// `Viewer::idx` points at).
    File { view_idx: usize },
    /// A quoted post (`>>no`): shown in the post modal.
    Post { no: u64 },
}

/// One attachment of the selected post in the attachment picker modal: a file
/// or a `>>no` reference to another post.
struct AttachItem {
    target: AttachTarget,
    thumb: String,
    name: String,
    meta: String,
}

/// Modal list of the selected post's attachments and quoted posts.
struct AttachModal {
    items: Vec<AttachItem>,
    idx: usize,
    scroll: f32,
    last: usize,
    hits: Vec<(f32, f32, f32, f32, usize)>,
}

/// Modal showing one post (opened from a `>>no` reference): its body text,
/// its files and its own attachments/quotes, which can be followed further
/// (`path` keeps the chain so Backspace/Esc steps back).
struct PostModal {
    /// Post numbers followed through `>>no`; the last one is shown.
    path: Vec<u64>,
    scroll: f32,
    idx: usize,
    last: usize,
    hits: Vec<(f32, f32, f32, f32, usize)>,
    /// clickable `>>no` boxes inside the shown post body (screen coordinates)
    ref_hits: Vec<(f32, f32, f32, f32, u64)>,
    /// cached body layout: (post no, body width, theme idx, layout)
    layout: Option<(u64, i32, usize, BodyLayout)>,
    max_scroll: f32,
    /// height of the body viewport from the last draw (PageUp/PageDown step)
    view_h: f32,
    /// vertical scroll of the entry list (files + quoted posts)
    list_scroll: f32,
}

impl PostModal {
    fn new(no: u64) -> PostModal {
        PostModal {
            path: vec![no],
            scroll: 0.0,
            idx: 0,
            last: usize::MAX,
            hits: Vec::new(),
            ref_hits: Vec::new(),
            layout: None,
            max_scroll: 0.0,
            view_h: 200.0,
            list_scroll: 0.0,
        }
    }

    fn cur(&self) -> u64 {
        *self.path.last().unwrap_or(&0)
    }

    /// Forget scroll/selection/layout: after following another post or going back.
    fn reset_view(&mut self) {
        self.scroll = 0.0;
        self.idx = 0;
        self.last = usize::MAX;
        self.hits.clear();
        self.ref_hits.clear();
        self.layout = None;
        self.max_scroll = 0.0;
        self.list_scroll = 0.0;
    }
}

/// One row of the save-destination browser.
#[derive(Clone, PartialEq, Debug)]
enum SaveRow {
    /// the folder currently shown — Enter saves into it
    Here,
    /// the parent folder — Space goes up
    Up,
    /// a subfolder name — Space opens it, Enter saves into it
    Sub(String),
}

/// Directory browser shown on `Y` / `:save`: pick the folder the file goes to.
/// Starts at `save_dir`; `Space` opens the highlighted folder, `Enter` saves into it.
struct SaveModal {
    dir: std::path::PathBuf,
    rows: Vec<SaveRow>,
    idx: usize,
    scroll: f32,
    last: usize,
    hits: Vec<(f32, f32, f32, f32, usize)>,
}

impl SaveModal {
    fn new(dir: std::path::PathBuf) -> SaveModal {
        let mut m = SaveModal {
            dir,
            rows: Vec::new(),
            idx: 0,
            scroll: 0.0,
            last: usize::MAX,
            hits: Vec::new(),
        };
        m.reload();
        m
    }

    /// Re-read the current folder: `Here`, `Up` and the subfolders sorted by name.
    fn reload(&mut self) {
        let mut rows = vec![SaveRow::Here];
        if self.dir.parent().is_some() {
            rows.push(SaveRow::Up);
        }
        let mut subs: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let p = e.path();
                let is_dir = match e.file_type() {
                    Ok(t) if t.is_dir() => true,
                    Ok(t) if t.is_symlink() => {
                        std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false)
                    }
                    _ => false,
                };
                if is_dir {
                    subs.push(e.file_name().to_string_lossy().to_string());
                }
            }
        }
        subs.sort_by_key(|n| n.to_lowercase());
        rows.extend(subs.into_iter().map(SaveRow::Sub));
        self.rows = rows;
        self.idx = 0;
        self.scroll = 0.0;
        self.last = usize::MAX;
    }

    /// Where saving to row `i` would put the file.
    fn dest(&self, i: usize) -> std::path::PathBuf {
        match self.rows.get(i) {
            Some(SaveRow::Up) => self
                .dir
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| self.dir.clone()),
            Some(SaveRow::Sub(n)) => self.dir.join(n),
            _ => self.dir.clone(),
        }
    }

    /// Open row `i` as a folder (Space): descend into a subfolder or go up.
    /// `Here` cannot be opened; returns false then.
    fn open(&mut self, i: usize) -> bool {
        let target = match self.rows.get(i) {
            Some(SaveRow::Up) => self.dir.parent().map(|p| p.to_path_buf()),
            Some(SaveRow::Sub(n)) => Some(self.dir.join(n)),
            _ => None,
        };
        match target {
            Some(d) => {
                self.dir = d;
                self.reload();
                true
            }
            None => false,
        }
    }

    /// Go to the parent folder (Backspace / Left), when there is one.
    fn up(&mut self) -> bool {
        match self.dir.parent().map(|p| p.to_path_buf()) {
            Some(d) => {
                self.dir = d;
                self.reload();
                true
            }
            None => false,
        }
    }
}

/// Signal lines left by the user in the compose temp file.
#[derive(Clone, Copy, PartialEq, Debug)]
enum ComposeSignal {
    Send,
    Cancel,
}

/// What the compose temp file currently means: plain post text, attached files
/// (from `file://...` tokens), the `:captcha` answer tokens and an optional
/// `:send` / `:cancel` signal line.
#[derive(Clone, Debug, Default)]
struct ComposeParsed {
    signal: Option<ComposeSignal>,
    text: String,
    files: Vec<std::path::PathBuf>,
    captcha: Option<Vec<String>>,
}

/// The generated captcha shown in the composer window. Its PNGs live in the
/// shared texture cache under keys derived from `req`.
struct CaptchaView {
    req: u64,
    id: String,
    challenge: posting::CaptchaChallenge,
    keyboard_b64: Vec<String>,
}

static REQ_SEQ: AtomicU64 = AtomicU64::new(1);
fn next_req_id() -> u64 {
    REQ_SEQ.fetch_add(1, Ordering::Relaxed)
}
fn captcha_img_key(req: u64) -> String {
    format!("captcha://{}/image", req)
}
fn captcha_kb_key(req: u64, i: usize) -> String {
    format!("captcha://{}/kb/{}", req, i)
}

/// A post being written in an external editor: chud polls `path` until the file
/// contains a `:send` line, a `:cancel` line, or is deleted.
struct ComposeModal {
    board: String,
    /// 0 = new thread, otherwise the thread number to reply to.
    thread: u64,
    /// dvach shows and validates its emoji captcha; lainchan needs none.
    needs_captcha: bool,
    path: std::path::PathBuf,
    raw: String,
    parsed: ComposeParsed,
    last_check: std::time::Instant,
    /// raw file contents for which `:send` was already tried (avoids retrying a broken file)
    last_handled: Option<String>,
    error: String,
    child: Option<std::process::Child>,
    /// request id of the captcha currently being loaded / shown
    captcha_req: u64,
    captcha: Option<CaptchaView>,
    captcha_error: String,
    /// true while the background worker is solving the captcha and posting
    posting: bool,
    /// request id of the in-flight post
    post_req: u64,
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = (b[i + 1] as char).to_digit(16);
            let l = (b[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (h, l) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Turn the part after `file://` into a local path. Absolute file URLs look
/// like `file:///path` (token starts with `/`); `file://localhost/path` works too.
fn file_url_to_path(token: &str) -> Option<std::path::PathBuf> {
    let rest = if let Some(r) = token.strip_prefix("localhost/") {
        format!("/{}", r)
    } else if let Some(r) = token.strip_prefix("localhost") {
        r.to_string()
    } else {
        token.to_string()
    };
    if rest.is_empty() {
        return None;
    }
    let decoded = percent_decode(&rest);
    if decoded.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(decoded))
    }
}

/// Remove every `file://...` token from one line, returning the cleaned line and
/// the local paths. Removed tokens leave no double spaces behind.
fn strip_file_refs(line: &str) -> (String, Vec<std::path::PathBuf>) {
    let mut out = String::new();
    let mut files = Vec::new();
    let mut rest = line;
    while let Some(pos) = rest.find("file://") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 7..];
        let end = after
            .find(|c: char| c.is_whitespace())
            .unwrap_or(after.len());
        let token = &after[..end];
        if let Some(p) = file_url_to_path(token) {
            files.push(p);
        }
        let tail = after[end..].trim_start_matches(|c: char| c == ' ' || c == '\t');
        if !tail.is_empty() && !out.trim().is_empty() {
            while out.ends_with(' ') || out.ends_with('\t') {
                out.pop();
            }
            out.push(' ');
        } else {
            while out.ends_with(' ') || out.ends_with('\t') {
                out.pop();
            }
        }
        rest = tail;
    }
    out.push_str(rest);
    (out.trim_end().to_string(), files)
}

/// Parse the compose temp file: drop `#chud` template/help lines, pick up the
/// `:send` / `:cancel` command lines, pull out `file://` attachments and leave
/// the clean post text.
fn parse_compose_raw(raw: &str) -> ComposeParsed {
    let mut parsed = ComposeParsed::default();
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("#chud") {
            continue;
        }
        if lower == ":send" {
            parsed.signal = Some(ComposeSignal::Send);
            continue;
        }
        if lower == ":cancel" {
            parsed.signal = Some(ComposeSignal::Cancel);
            continue;
        }
        if lower == ":captcha" || lower.starts_with(":captcha ") || lower.starts_with(":captcha\t")
        {
            let rest = trimmed[":captcha".len()..].trim();
            parsed.captcha = Some(rest.split_whitespace().map(|t| t.to_string()).collect());
            continue;
        }
        let (clean, mut refs) = strip_file_refs(line);
        parsed.files.append(&mut refs);
        if clean.trim().is_empty() && !line.trim().is_empty() {
            continue;
        }
        lines.push(clean);
    }
    while lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        lines.pop();
    }
    while lines.first().map(|l| l.trim().is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    parsed.text = lines.join("\n");
    parsed
}

/// Resolve the editor command: `editor_cmd` setting, else $VISUAL, else $EDITOR,
/// else `vi`. The temp file path replaces `{file}` or is appended as the last arg.
fn editor_argv(cmd: &str, path: &std::path::Path) -> (String, Vec<String>) {
    let mut raw = cmd.trim().to_string();
    if raw.is_empty() {
        for key in ["VISUAL", "EDITOR"] {
            if let Ok(v) = std::env::var(key) {
                if !v.trim().is_empty() {
                    raw = v.trim().to_string();
                    break;
                }
            }
        }
    }
    if raw.is_empty() {
        raw = "vi".into();
    }
    let p = path.to_string_lossy().to_string();
    let has_file = raw.contains("{file}");
    let mut parts: Vec<String> = raw
        .split_whitespace()
        .map(|t| t.replace("{file}", &p))
        .collect();
    if parts.is_empty() {
        parts.push("vi".into());
    }
    let prog = parts.remove(0);
    if !has_file {
        parts.push(p);
    }
    (prog, parts)
}

fn editor_display(cmd: &str) -> String {
    let t = cmd.trim();
    if !t.is_empty() {
        return t.split_whitespace().next().unwrap_or("vi").to_string();
    }
    for key in ["VISUAL", "EDITOR"] {
        if let Ok(v) = std::env::var(key) {
            if let Some(first) = v.split_whitespace().next() {
                return first.to_string();
            }
        }
    }
    "vi".into()
}

fn compose_template(lang: Lang, needs_captcha: bool) -> String {
    let mut out = format!(
        "{}\n{}\n{}\n",
        tr(
            lang,
            "#chud: напишите пост ниже; file:///путь/к/файлу прикрепит файл и будет убран из текста"
        ),
        tr(
            lang,
            "#chud: чтобы отправить, оставьте в конце отдельную строку :send"
        ),
        tr(
            lang,
            "#chud: чтобы отменить, оставьте отдельную строку :cancel или удалите этот файл"
        ),
    );
    if needs_captcha {
        out.push_str(&format!(
            "{}\n{}\n{}\n{}\n:captcha ? ? ? ?\n",
            tr(
                lang,
                "#chud: капча показана в окне chud: фигуры на картинке и 8 пронумерованных иконок"
            ),
            tr(
                lang,
                "#chud: в строке :captcha вместо ? впишите номера иконок (1-8), подходящих к фигурам на картинке"
            ),
            tr(
                lang,
                "#chud: если нужной фигуры нет среди иконок, впишите -1 (универсальный токен «нет»)"
            ),
            tr(
                lang,
                "#chud: порядок фигур не важен; :send отправит пост после проверки капчи"
            ),
        ));
    }
    out
}

fn new_compose_path() -> std::path::PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("chud-post-{}-{}.txt", std::process::id(), ts))
}

fn open_compose(app: &mut App) {
    if app.sites_view || app.board.as_deref().unwrap_or("").is_empty() {
        app.status = tr(app.lang, "сначала откройте доску или тред").into();
        return;
    }
    let (supported, needs_captcha) = app
        .cfg
        .site_cfg(&app.site)
        .map(|s| (posting::supports_posting(s), s.kind == "dvach"))
        .unwrap_or((false, false));
    if !supported {
        app.status = tr(
            app.lang,
            "отправка постов пока поддерживается только на dvach и lainchan",
        )
        .into();
        return;
    }
    let board = app.board.clone().unwrap_or_default();
    let thread = app.thread.as_ref().map(|t| t.no).unwrap_or(0);
    let path = new_compose_path();
    let raw = compose_template(app.lang, needs_captcha);
    if let Err(e) = std::fs::write(&path, &raw) {
        app.status = tf(
            app.lang,
            "не удалось создать временный файл поста: {e}",
            &[("e", &e.to_string())],
        );
        return;
    }
    let (prog, args) = editor_argv(&app.cfg.editor_cmd, &path);
    let child = match std::process::Command::new(&prog).args(&args).spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            app.status = tf(
                app.lang,
                "не удалось запустить редактор {editor}: {e}",
                &[("editor", &prog), ("e", &e.to_string())],
            );
            return;
        }
    };
    let parsed = parse_compose_raw(&raw);
    app.status = tf(
        app.lang,
        "редактор открыт: {path}",
        &[("path", &path.display().to_string())],
    );
    app.compose_modal = Some(ComposeModal {
        board,
        thread,
        needs_captcha,
        path,
        raw,
        parsed,
        last_check: std::time::Instant::now(),
        last_handled: None,
        error: String::new(),
        child: Some(child),
        captcha_req: 0,
        captcha: None,
        captcha_error: String::new(),
        posting: false,
        post_req: 0,
    });
    if needs_captcha {
        request_captcha(app);
    }
}

/// Ask the network worker for a fresh emoji captcha and show it in the composer.
fn request_captcha(app: &mut App) {
    let site = app.site.clone();
    let Some(m) = app.compose_modal.as_mut() else {
        return;
    };
    let req = next_req_id();
    m.captcha_req = req;
    m.captcha = None;
    m.captcha_error.clear();
    let _ = app.cmd_tx.send(Cmd::CaptchaStart { req, site });
}

fn close_compose_files(m: &mut ComposeModal) {
    let _ = std::fs::remove_file(&m.path);
    if let Some(mut c) = m.child.take() {
        if matches!(c.try_wait(), Ok(None)) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn cancel_compose(app: &mut App) {
    if let Some(mut m) = app.compose_modal.take() {
        close_compose_files(&mut m);
    }
    app.status = tr(app.lang, "отправка отменена").into();
}

/// Result of reading the `:captcha` line of the compose temp file.
enum CaptchaAnswer {
    Ready(Vec<usize>),
    /// At least one selected shape is marked absent (`-1`): ask for a fresh captcha.
    Missing,
    Invalid(String),
}

fn parse_captcha_answer(lang: Lang, tokens: &[String], kb_len: usize) -> CaptchaAnswer {
    if tokens.is_empty() {
        return CaptchaAnswer::Invalid(
            tr(
                lang,
                "капча: в строке :captcha нужно 4 токена (номера иконок 1-8 или -1)",
            )
            .into(),
        );
    }
    if tokens.len() != 4 {
        return CaptchaAnswer::Invalid(tf(
            lang,
            "капча: в строке :captcha нужно 4 токена, сейчас {n}",
            &[("n", &tokens.len().to_string())],
        ));
    }
    let mut indices = Vec::new();
    let mut missing = false;
    for tok in tokens {
        if tok == "?" {
            return CaptchaAnswer::Invalid(
                tr(
                    lang,
                    "капча: замените ? в строке :captcha номерами иконок (1-8) или -1",
                )
                .into(),
            );
        }
        if tok == "-1" {
            missing = true;
            continue;
        }
        let n: usize = match tok.parse() {
            Ok(n) => n,
            Err(_) => {
                return CaptchaAnswer::Invalid(tf(
                    lang,
                    "капча: нужен номер иконки от 1 до {max} или -1, а не {token}",
                    &[("max", &kb_len.to_string()), ("token", tok)],
                ))
            }
        };
        if n < 1 || n > kb_len {
            return CaptchaAnswer::Invalid(tf(
                lang,
                "капча: нужен номер иконки от 1 до {max} или -1, а не {token}",
                &[("max", &kb_len.to_string()), ("token", tok)],
            ));
        }
        indices.push(n - 1);
    }
    if missing {
        return CaptchaAnswer::Missing;
    }
    if indices.is_empty() {
        return CaptchaAnswer::Invalid(tr(lang, "капча: не выбрано ни одной иконки").into());
    }
    CaptchaAnswer::Ready(indices)
}

/// Poll the compose temp file (about 5 times a second) while the external editor
/// writes it: update the preview, and act when `:send`, `:cancel` or deletion appears.
fn poll_compose(app: &mut App) {
    let Some(m) = app.compose_modal.as_mut() else {
        return;
    };
    if m.last_check.elapsed() < std::time::Duration::from_millis(200) {
        return;
    }
    m.last_check = std::time::Instant::now();
    if m.posting {
        return;
    }
    if let Some(c) = m.child.as_mut() {
        if matches!(c.try_wait(), Ok(Some(_))) {
            m.child = None;
        }
    }
    let raw = match std::fs::read_to_string(&m.path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            cancel_compose(app);
            return;
        }
        Err(e) => {
            m.error = tf(
                app.lang,
                "не удалось прочитать файл поста: {e}",
                &[("e", &e.to_string())],
            );
            return;
        }
    };
    if raw != m.raw {
        m.raw = raw;
        m.parsed = parse_compose_raw(&m.raw);
        m.error.clear();
    }
    match m.parsed.signal {
        Some(ComposeSignal::Cancel) => {
            cancel_compose(app);
        }
        Some(ComposeSignal::Send) => {
            if m.last_handled.as_deref() == Some(m.raw.as_str()) {
                return;
            }
            let missing: Vec<String> = m
                .parsed
                .files
                .iter()
                .filter(|p| !p.is_file())
                .map(|p| p.display().to_string())
                .collect();
            if !missing.is_empty() {
                m.error = tf(
                    app.lang,
                    "файл не найден: {path}",
                    &[("path", &missing.join(", "))],
                );
                m.last_handled = Some(m.raw.clone());
                return;
            }
            let lang = app.lang;
            if !m.needs_captcha {
                let board = m.board.clone();
                let thread = m.thread;
                let text = m.parsed.text.clone();
                let files = m.parsed.files.clone();
                let req = next_req_id();
                m.posting = true;
                m.post_req = req;
                m.error.clear();
                m.last_handled = Some(m.raw.clone());
                let _ = app.cmd_tx.send(Cmd::Post {
                    req,
                    site: app.site.clone(),
                    board,
                    thread,
                    text,
                    files,
                    captcha_id: String::new(),
                    challenge: posting::CaptchaChallenge::default(),
                    keyboard_b64: Vec::new(),
                    target_indices: Vec::new(),
                });
                app.status = tr(app.lang, "отправляю пост…").into();
                return;
            }
            let Some(cap) = m.captcha.as_ref() else {
                m.error = if m.captcha_error.is_empty() {
                    tr(lang, "капча ещё не загружена, подождите").into()
                } else {
                    tf(lang, "капча: {error}", &[("error", &m.captcha_error)])
                };
                m.last_handled = Some(m.raw.clone());
                return;
            };
            let tokens = m.parsed.captcha.clone().unwrap_or_default();
            match parse_captcha_answer(lang, &tokens, cap.keyboard_b64.len()) {
                CaptchaAnswer::Invalid(msg) => {
                    m.error = msg;
                    m.last_handled = Some(m.raw.clone());
                }
                CaptchaAnswer::Missing => {
                    m.error = tr(
                        lang,
                        "капча: есть -1; запрашиваю новую капчу — обновите строку :captcha и :send",
                    )
                    .into();
                    m.last_handled = Some(m.raw.clone());
                    request_captcha(app);
                }
                CaptchaAnswer::Ready(target_indices) => {
                    let board = m.board.clone();
                    let thread = m.thread;
                    let text = m.parsed.text.clone();
                    let files = m.parsed.files.clone();
                    let captcha_id = cap.id.clone();
                    let challenge = cap.challenge.clone();
                    let keyboard_b64 = cap.keyboard_b64.clone();
                    let req = next_req_id();
                    m.posting = true;
                    m.post_req = req;
                    m.error.clear();
                    m.last_handled = Some(m.raw.clone());
                    let _ = app.cmd_tx.send(Cmd::Post {
                        req,
                        site: app.site.clone(),
                        board,
                        thread,
                        text,
                        files,
                        captcha_id,
                        challenge,
                        keyboard_b64,
                        target_indices,
                    });
                    app.status = tr(app.lang, "отправляю пост…").into();
                }
            }
        }
        None => {}
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Focus {
    List,
    Thread,
}

/// A modal layer suspended underneath the currently open one, so closing the
/// top layer (Esc) brings the previous one back: e.g. post modal → its
/// attachment picker → image preview, stepping back through the whole chain.
enum PastModal {
    Attach(AttachModal),
    Post(PostModal),
}

struct App {
    cfg: Config,
    theme_idx: usize,
    site: String,
    sites_view: bool,
    site_names: Vec<String>,
    site_idx: usize,
    boards: Vec<Board>,
    board_idx: usize,
    board: Option<String>,
    catalog: Vec<Thread>,
    cat_idx: usize,
    thread: Option<Thread>,
    post_idx: usize,
    /// post to select once the thread requested by a link finishes loading:
    /// (board, post number)
    pending_post: Option<(String, u64)>,
    focus: Focus,
    list_scroll: f32,
    thread_scroll: f32,
    status: String,
    busy: u32,
    // settings
    settings_open: bool,
    set_idx: usize,
    editing: Option<String>,
    settings_scroll: f32,
    settings_sel_last: usize,
    theme_pick_last: usize,
    set_hits: Vec<(f32, f32, f32, f32, usize)>,
    theme_picker: bool,
    theme_pick_idx: usize,
    theme_pick_scroll: f32,
    theme_picker_hits: Vec<(f32, f32, f32, f32, usize)>,
    theme_picker_view: (f32, f32, f32, f32),
    theme_pick_orig: usize,
    // font picker
    fonts_list: Vec<(String, String)>,
    font_picker: bool,
    font_pick_idx: usize,
    font_pick_scroll: f32,
    font_picker_hits: Vec<(f32, f32, f32, f32, usize)>,
    font_pick_orig: String,
    font_pick_last: usize,
    mouse: Option<(f32, f32)>,
    /// true once the pointer really moved (or clicked); any key press clears it,
    /// so hover-driven UI ignores a cursor that simply happens to rest somewhere
    mouse_active: bool,
    /// Laid-out flag textures for the language picker (one per Lang, lazily built).
    flags: Vec<Option<Texture>>,
    // language picker
    lang: Lang,
    lang_picker: bool,
    lang_pick_idx: usize,
    lang_picker_hits: Vec<(f32, f32, f32, f32, usize)>,
    lang_pick_orig: Lang,
    // measured line heights of the current UI fonts (small/body/bold); row heights and
    // header/footer bands are derived from them so an unusual font never overlaps rows
    m_small: f32,
    m_body: f32,
    m_bold: f32,
    // cmdline
    cmdline: Option<String>,
    help_open: bool,
    help_scroll: f32,
    viewer: Option<Viewer>,
    attach: Option<AttachModal>,
    post_modal: Option<PostModal>,
    save_modal: Option<SaveModal>,
    compose_modal: Option<ComposeModal>,
    /// SDL clipboard: `y` puts the thread/post link there as plain text
    clipboard: sdl3::clipboard::ClipboardUtil,
    /// modal layers underneath the open one (attach picker / post modal)
    modal_past: Vec<PastModal>,
    /// clickable `>>no` boxes of the thread body of the last drawn frame
    ref_hits: Vec<(f32, f32, f32, f32, u64)>,
    load_err: Option<String>,
    // rendering
    tv: Option<ThreadView>,
    tv_dirty: bool,
    texts: Pool,
    images: HashMap<String, Texture>,
    img_paths: HashMap<String, String>,
    img_bytes: Vec<(String, Vec<u8>)>,
    pending: HashSet<String>,
    /// video downloads keyed by url
    files: HashMap<String, FileState>,
    /// urls that must be copied to the chosen folder as soon as the download finishes
    save_after: HashMap<String, (String, std::path::PathBuf)>,
    /// running mpv process and the url it plays
    mpv: Option<std::process::Child>,
    mpv_cur: Option<String>,
    /// video url the user asked to play (Space); launched as soon as it is downloaded
    video_want_play: Option<String>,
    gg: bool,
    cmd_tx: Sender<Cmd>,
    ev_rx: Receiver<Ev>,
    quit: bool,
}

/// What each setting is for and when it matters (shown as a hover tooltip).
const SETTING_HELP: &[(&str, &str)] = &[
    (
        "site",
        "сайт, борды которого читаются сейчас; Enter открывает его сразу, без экрана сайтов. Сам список сайтов (адреса, движок, прокси, куки) задаётся в config.json в разделе sites",
    ),
    (
        "theme",
        "палитра интерфейса; Enter открывает список всех тем с образцами цветов и живым предпросмотром, применится по Enter, отменится по Esc",
    ),
    (
        "font",
        "шрифт интерфейса; Enter открывает список всех моноширинных шрифтов системы с живым предпросмотром (список строится заново из fontconfig), применится по Enter, отменится по Esc",
    ),
    (
        "lang",
        "язык интерфейса; Enter открывает список языков с живым предпросмотром, применяется по Enter и сохраняется в config.json (lang)",
    ),
    (
        "proxy",
        "адрес прокси, через который читалка ходит в сеть: socks5h://127.0.0.1:9050 (Tor) или http://host:port. Нужен для сайтов, закрытых от прямого доступа — 4chan, endchan, kohlchan, leftypol через Tor; пусто — напрямую",
    ),
    (
        "proxy_all",
        "on — весь трафик идёт через proxy (когда напрямую не работает ничего); off — прокси только для сайтов из proxy_sites и тех, у кого в sites.*.need_proxy стоит true",
    ),
    (
        "proxy_sites",
        "сайты через запятую (dvach,4chan), которым нужен прокси дополнительно к флагу need_proxy из config.json; пусто или none — очистить список",
    ),
    (
        "firefox_profile",
        "каталог профиля Firefox, из которого берутся куки (cookies.sqlite) — прежде всего cf_clearance для сайтов за Cloudflare (leftypol). Куки читаются на каждый запрос, так что после входа на сайт в Firefox достаточно перезапроса (r), перезапуск не нужен",
    ),
    (
        "user_agent",
        "каким браузером представляется читалка. Пусто — UA по умолчанию; для сайтов с cf_clearance должен совпадать с версией Firefox, в котором получена кука (обычно подставляется сам из compatibility.ini профиля)",
    ),
    (
        "save_dir",
        "папка, с которой начинается выбор места сохранения по Y и :save (каталог создаётся при сохранении, ~ раскрывается в домашний); сам файл кладётся в выбранную в списке папку",
    ),
    (
        "player_cmd",
        "команда плеера, которую запускает Space/Enter в просмотре видео: по умолчанию mpv, путь к скачанному файлу дописывается в конец. Можно задать свои флаги и плеер (vlc --fullscreen), а также подстановки {file} и {name}",
    ),
    (
        "editor_cmd",
        "команда редактора для написания постов (клавиша i): пусто — $VISUAL, затем $EDITOR, иначе vi; путь к временному файлу дописывается в конец, поддерживается подстановка {file}; на dvach в шаблоне есть строка :captcha для ответа капчи, на lainchan её нет; пример: nvim или kitty -e nvim",
    ),
];

fn font_display(list: &[(String, String)], configured: &str, lang: Lang) -> String {
    if configured.trim().is_empty() {
        return tr(lang, "по умолчанию").into();
    }
    for (name, path) in list {
        if !path.is_empty() && path == configured {
            return name.clone();
        }
    }
    std::path::Path::new(configured)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| configured.to_string())
}

fn settings_fields(app: &App) -> Vec<(String, String)> {
    let cfg = &app.cfg;
    vec![
        ("site".into(), cfg.site.clone()),
        ("theme".into(), cfg.theme.clone()),
        (
            "font".into(),
            font_display(&app.fonts_list, &cfg.font, app.lang),
        ),
        ("lang".into(), app.lang.native().to_string()),
        ("proxy".into(), cfg.proxy.clone()),
        ("proxy_all".into(), on_off(cfg.proxy_all)),
        ("proxy_sites".into(), cfg.proxy_sites.join(",")),
        ("firefox_profile".into(), cfg.firefox_profile.clone()),
        ("user_agent".into(), cfg.user_agent.clone()),
        ("save_dir".into(), cfg.save_dir.clone()),
        ("player_cmd".into(), cfg.player_cmd.clone()),
        ("editor_cmd".into(), cfg.editor_cmd.clone()),
    ]
}

fn on_off(b: bool) -> String {
    if b {
        "on".into()
    } else {
        "off".into()
    }
}

fn parse_on_off(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "on" | "1" | "true" | "yes" | "да" | "вкл" => Some(true),
        "off" | "0" | "false" | "no" | "нет" | "выкл" | "" => Some(false),
        _ => None,
    }
}

/// Localised "default" word for the font setting (matched in the current UI language).
fn lang_is_default_word(lang: Lang, v: &str) -> bool {
    let lv = v.trim().to_lowercase();
    lv == tr(lang, "по умолчанию").to_lowercase()
}

/// Apply one settings field by name; used by both the settings screen and :set.
fn apply_setting(app: &mut App, key: &str, val: &str) {
    match key {
        "site" => app.choose_site(val.trim().to_string()),
        "theme" => {
            app.cfg.theme = val.trim().to_string();
            app.theme_idx = theme::index_of(val.trim());
            app.tv_dirty = true;
        }
        "font" => {
            let v = val.trim();
            if v.is_empty()
                || v == "-"
                || v == "default"
                || v.eq_ignore_ascii_case("по умолчанию")
                || lang_is_default_word(app.lang, v)
            {
                app.cfg.font = String::new();
            } else if std::path::Path::new(v).exists() {
                app.cfg.font = v.to_string();
            } else if let Some((_, p)) = app
                .fonts_list
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(v))
            {
                app.cfg.font = p.clone();
            } else {
                app.status = tf(app.lang, "шрифт не найден: {v}", &[("v", v)]);
                return;
            }
            app.tv_dirty = true;
        }
        "lang" => match Lang::parse(val) {
            Some(l) => {
                app.lang = l;
                app.cfg.lang = l.code().to_string();
            }
            None => {
                app.status = tf(
                    app.lang,
                    ":set {key} — неизвестный параметр (есть: {list})",
                    &[("key", "lang"), ("list", "ru, en, de, es, fr, zh")],
                );
                return;
            }
        },
        "proxy" => app.cfg.proxy = val.trim().to_string(),
        "proxy_all" => match parse_on_off(val) {
            Some(b) => app.cfg.proxy_all = b,
            None => app.status = tr(app.lang, "proxy_all: on или off").into(),
        },
        "proxy_sites" => {
            let v = val.trim();
            app.cfg.proxy_sites = if v.is_empty() || v == "none" || v == "-" {
                Vec::new()
            } else {
                v.split(|c| c == ',' || c == ' ')
                    .map(|x| x.trim())
                    .filter(|x| !x.is_empty())
                    .map(|x| x.to_string())
                    .collect()
            };
        }
        "firefox_profile" | "ffprofile" => app.cfg.firefox_profile = val.trim().to_string(),
        "user_agent" | "ua" => app.cfg.user_agent = val.trim().to_string(),
        "save_dir" | "savedir" => app.cfg.save_dir = val.trim().to_string(),
        "player_cmd" | "player" => {
            let v = val.trim();
            app.cfg.player_cmd = if v.is_empty() {
                "mpv".to_string()
            } else {
                v.to_string()
            };
        }
        "editor_cmd" | "editor" => app.cfg.editor_cmd = val.trim().to_string(),
        _ => {}
    }
}

impl App {
    /// Current theme with contrast-corrected foreground colors (see `Theme::resolved`).
    fn theme(&self) -> Theme {
        theme::THEMES[self.theme_idx].resolved()
    }

    /// Remember the line heights of the freshly loaded fonts.
    fn set_metrics(&mut self, fonts: &Fonts) {
        self.m_small = fonts.small.height().max(10) as f32;
        self.m_body = fonts.body.height().max(12) as f32;
        self.m_bold = fonts.bold.height().max(14) as f32;
    }
    fn head_h(&self) -> f32 {
        (self.m_bold + 10.0).max(HEADER_H)
    }
    fn foot_h(&self) -> f32 {
        (self.m_small + 9.0).max(FOOTER_H)
    }
    /// row height of the save-destination browser
    fn save_row_h(&self) -> f32 {
        (self.m_body + 12.0).max(26.0)
    }
    fn site_row(&self) -> f32 {
        (self.m_bold + self.m_small + 14.0).max(SITE_ROW)
    }
    fn board_row(&self) -> f32 {
        (self.m_body + 10.0).max(BOARD_ROW)
    }
    /// meta line + title + up to two wrapped preview lines
    fn cat_row(&self) -> f32 {
        (3.0 + self.m_small + 2.0 + self.m_bold + 2.0 + self.m_small * 2.2 + 8.0).max(CAT_ROW)
    }
    /// offset of a post's body below the top of its slot (meta line sits above it)
    fn post_head_h(&self) -> f32 {
        4.0 + self.m_small + 2.0
    }

    fn init_sites(&mut self) {
        self.site_names = self.cfg.sites.keys().cloned().collect();
        if !self.site_names.iter().any(|n| n == &self.site) {
            self.site_names.insert(0, self.site.clone());
        }
        self.site_idx = self
            .site_names
            .iter()
            .position(|n| n == &self.site)
            .unwrap_or(0);
        self.sites_view = true;
    }

    fn choose_site(&mut self, name: String) {
        self.site = name;
        self.cfg.site = self.site.clone();
        self.cfg.save();
        self.sites_view = false;
        self.board = None;
        self.catalog.clear();
        self.cat_idx = 0;
        self.thread = None;
        self.tv = None;
        self.list_scroll = 0.0;
        self.focus = Focus::List;
        self.pending_post = None;
        self.modal_past.clear();
        self.request_boards();
    }

    fn request_boards(&mut self) {
        self.busy += 1;
        self.load_err = None;
        self.status = tf(self.lang, "загружаю борды {site}", &[("site", &self.site)]);
        let _ = self.cmd_tx.send(Cmd::Boards(self.site.clone()));
    }
    fn request_catalog(&mut self, board: &str) {
        self.busy += 1;
        self.status = tf(self.lang, "загружаю каталог /{board}/", &[("board", board)]);
        let _ = self
            .cmd_tx
            .send(Cmd::Catalog(self.site.clone(), board.to_string()));
    }
    fn request_thread(&mut self, no: u64) {
        let board = match &self.board {
            Some(b) => b.clone(),
            None => return,
        };
        self.busy += 1;
        self.pending_post = None;
        let nos = no.to_string();
        self.status = tf(self.lang, "загружаю тред {no}", &[("no", &nos)]);
        let _ = self.cmd_tx.send(Cmd::Thread(self.site.clone(), board, no));
    }

    /// Open the thread (and post, when the link points at one) from `chud <link>`:
    /// switch to the owning site, load its catalog and the thread itself. The
    /// archive post permalink has no thread number, so the post number is sent and
    /// the chan4 adapter resolves the thread through the archive API.
    fn open_link(&mut self, link: sites::ThreadLink) {
        self.site = link.site.clone();
        self.site_idx = self
            .site_names
            .iter()
            .position(|n| n == &link.site)
            .unwrap_or(0);
        self.sites_view = false;
        self.boards.clear();
        self.board_idx = 0;
        self.board = Some(link.board.clone());
        self.catalog.clear();
        self.cat_idx = 0;
        self.thread = None;
        self.tv = None;
        self.list_scroll = 0.0;
        self.thread_scroll = 0.0;
        self.focus = Focus::List;
        self.modal_past.clear();
        self.request_catalog(&link.board);
        let target = if link.thread > 0 {
            link.thread
        } else {
            link.post.unwrap_or(0)
        };
        if target > 0 {
            self.request_thread(target);
            if let Some(post) = link.post {
                self.pending_post = Some((link.board.clone(), post));
            }
        }
    }
    fn request_image(&mut self, url: &str) {
        if url.is_empty() || self.images.contains_key(url) || self.pending.contains(url) {
            return;
        }
        self.pending.insert(url.to_string());
        let _ = self
            .cmd_tx
            .send(Cmd::Image(self.site.clone(), url.to_string()));
    }

    /// Download a video file into the disk cache (deduped; Failed entries are retried).
    fn request_file(&mut self, url: &str) {
        if url.is_empty() {
            return;
        }
        match self.files.get(url) {
            Some(FileState::Running { .. }) | Some(FileState::Ready) => return,
            _ => {}
        }
        let (dst, _) = img_temp_path(url);
        if dst.exists() {
            // already in the disk cache from an earlier run
            self.files.insert(url.to_string(), FileState::Ready);
            return;
        }
        self.files.insert(
            url.to_string(),
            FileState::Running {
                got: 0,
                total: None,
            },
        );
        let _ = self
            .cmd_tx
            .send(Cmd::File(self.site.clone(), url.to_string(), dst));
    }

    fn request_images(&mut self, th: &Thread) {
        let mut n = 0;
        for p in &th.posts {
            for f in &p.files {
                if n > 60 {
                    return;
                }
                let url = f.thumb.clone().unwrap_or_else(|| f.src.clone());
                if url.is_empty() || self.images.contains_key(&url) || self.pending.contains(&url) {
                    continue;
                }
                self.pending.insert(url.clone());
                let _ = self.cmd_tx.send(Cmd::Image(self.site.clone(), url));
                n += 1;
            }
        }
    }

    fn handle_event(&mut self, ev: Ev) {
        match ev {
            Ev::Boards(site, res) => {
                self.busy = self.busy.saturating_sub(1);
                if site != self.site {
                    return;
                }
                match res {
                    Ok(b) => {
                        self.load_err = None;
                        let n = b.len().to_string();
                        self.status = tf(self.lang, "борд: {n}", &[("n", &n)]);
                        self.boards = b;
                        self.board_idx = 0;
                    }
                    Err(e) => {
                        self.status = tf(self.lang, "борды: {e}", &[("e", &e)]);
                        self.load_err = Some(e);
                    }
                }
            }
            Ev::Catalog(site, board, res) => {
                self.busy = self.busy.saturating_sub(1);
                if site != self.site || Some(&board) != self.board.as_ref() {
                    return;
                }
                match res {
                    Ok(t) => {
                        let n = t.len().to_string();
                        self.status = tf(
                            self.lang,
                            "/{board}/: тредов {n}",
                            &[("board", &board), ("n", &n)],
                        );
                        self.catalog = t;
                        self.cat_idx = 0;
                        self.list_scroll = 0.0;
                    }
                    Err(e) => {
                        self.status = tf(self.lang, "каталог: {e}", &[("e", &e)]);
                        self.load_err = Some(e);
                    }
                }
            }
            Ev::Thread(site, board, no, res) => {
                self.busy = self.busy.saturating_sub(1);
                if site != self.site || Some(&board) != self.board.as_ref() {
                    return;
                }
                match res {
                    Ok(th) => {
                        let n = th.posts.len().to_string();
                        let nos = no.to_string();
                        self.status = tf(
                            self.lang,
                            "тред {no}: постов {n}",
                            &[("no", &nos), ("n", &n)],
                        );
                        let mut sel = 0usize;
                        if let Some((pb, pno)) = self.pending_post.take() {
                            if pb == board {
                                if let Some(i) = th.posts.iter().position(|p| p.no == pno) {
                                    sel = i;
                                }
                            }
                        }
                        self.request_images(&th);
                        self.thread = Some(th);
                        self.post_idx = sel;
                        self.thread_scroll = 0.0;
                        self.focus = Focus::Thread;
                        self.tv_dirty = true;
                    }
                    Err(e) => {
                        self.status = tf(self.lang, "тред: {e}", &[("e", &e)]);
                        self.load_err = Some(e);
                    }
                }
            }
            Ev::FileProgress(url, got, total) => {
                if let Some(st) = self.files.get_mut(&url) {
                    *st = FileState::Running { got, total };
                }
            }
            Ev::FileReady(url, res) => match res {
                Ok(path) => {
                    self.files.insert(url.clone(), FileState::Ready);
                    let viewing = self
                        .viewer
                        .as_ref()
                        .and_then(|v| v.items.get(v.idx))
                        .map(|i| i.url == url)
                        .unwrap_or(false);
                    if let Some((name, dir)) = self.save_after.remove(&url) {
                        save_ready_file(self, &url, &name, &dir);
                    }
                    let wanted = self.video_want_play.as_deref() == Some(url.as_str());
                    if viewing && is_video_url(&url) && wanted {
                        self.video_want_play = None;
                        let name = self
                            .viewer
                            .as_ref()
                            .and_then(|v| v.items.get(v.idx))
                            .map(|i| i.name.clone())
                            .unwrap_or_default();
                        play_video(self, &url, &path, &name);
                    }
                }
                Err(e) => {
                    let short: String = e.chars().take(80).collect();
                    self.files.insert(url.clone(), FileState::Failed(e));
                    self.status = tf(self.lang, "видео: {e}", &[("e", &short)]);
                }
            },
            Ev::Image(url, res) => {
                self.pending.remove(&url);
                match res {
                    Ok(bytes) => self.img_bytes.push((url, bytes)),
                    Err(e) => {
                        let short: String = e.chars().take(80).collect();
                        self.status = tf(self.lang, "картинка: {e}", &[("e", &short)]);
                        if let Some(v) = &self.viewer {
                            if v.items.get(v.idx).map(|i| i.url.as_str()) == Some(url.as_str()) {
                                self.viewer = None;
                                restore_past(self);
                            }
                        }
                    }
                }
            }
            Ev::Captcha(req, res) => {
                let belongs = self
                    .compose_modal
                    .as_ref()
                    .map(|m| m.captcha_req == req)
                    .unwrap_or(false);
                if !belongs {
                    return;
                }
                match res {
                    Ok(data) => {
                        let posting::CaptchaData {
                            id,
                            challenge,
                            image_png,
                            keyboard_png,
                            keyboard_b64,
                        } = data;
                        self.img_bytes.push((captcha_img_key(req), image_png));
                        for (i, png) in keyboard_png.into_iter().enumerate() {
                            self.img_bytes.push((captcha_kb_key(req, i), png));
                        }
                        if let Some(m) = self.compose_modal.as_mut() {
                            m.captcha = Some(CaptchaView {
                                req,
                                id,
                                challenge,
                                keyboard_b64,
                            });
                            m.captcha_error.clear();
                        }
                        self.status =
                            tr(self.lang, "капча загружена: впишите номера в файл и :send").into();
                    }
                    Err(e) => {
                        if let Some(m) = self.compose_modal.as_mut() {
                            m.captcha_error = e.clone();
                        }
                        self.status = tf(self.lang, "капча: {error}", &[("error", &e)]);
                    }
                }
            }
            Ev::Posted(req, res) => {
                let belongs = self
                    .compose_modal
                    .as_ref()
                    .map(|m| m.posting && m.post_req == req)
                    .unwrap_or(false);
                if !belongs {
                    return;
                }
                let lang = self.lang;
                match res {
                    Ok(posting::PostOutcome::Posted { num, thread }) => {
                        let (board, modal_thread) = match self.compose_modal.as_ref() {
                            Some(m) => (m.board.clone(), m.thread),
                            None => return,
                        };
                        if let Some(mut m) = self.compose_modal.take() {
                            close_compose_files(&mut m);
                        }
                        self.status =
                            tf(lang, "отправлено: пост №{no}", &[("no", &num.to_string())]);
                        let follow = if thread > 0 { thread } else { modal_thread };
                        if follow > 0 && self.board.as_deref() == Some(board.as_str()) {
                            self.request_thread(follow);
                            // request_thread clears pending_post, set it afterwards so
                            // the reloaded thread selects and scrolls to our new post.
                            self.pending_post = Some((board, num));
                        }
                    }
                    Ok(posting::PostOutcome::CaptchaRetry(reason)) => {
                        request_captcha(self);
                        if let Some(m) = self.compose_modal.as_mut() {
                            m.posting = false;
                            m.error = tf(
                                lang,
                                "капча не принята: {reason}; обновите строку :captcha и :send",
                                &[("reason", &reason)],
                            );
                        }
                        self.status =
                            tr(lang, "капча обновлена: впишите новые номера в файл").into();
                    }
                    Ok(posting::PostOutcome::Failed(code, msg)) => {
                        if let Some(m) = self.compose_modal.as_mut() {
                            m.posting = false;
                            let err = format!("{}: {}", code, msg);
                            m.error = tf(
                                lang,
                                "не удалось отправить пост: {error}",
                                &[("error", &err)],
                            );
                        }
                    }
                    Err(e) => {
                        if let Some(m) = self.compose_modal.as_mut() {
                            m.posting = false;
                            m.error =
                                tf(lang, "не удалось отправить пост: {error}", &[("error", &e)]);
                        }
                    }
                }
            }
        }
    }
}

/// Video file extensions understood by mpv (4chan/dvach mostly serve webm/mp4).
const VIDEO_EXTS: &[&str] = &[
    "webm", "mp4", "m4v", "mov", "mkv", "avi", "mpg", "mpeg", "ts", "ogv", "3gp",
];

fn is_video_ext(s: &str) -> bool {
    let ext = s
        .rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    VIDEO_EXTS.iter().any(|v| *v == ext)
}

fn is_video_url(url: &str) -> bool {
    is_video_ext(url)
}

fn file_is_video(f: &FileRef) -> bool {
    f.mime.to_ascii_lowercase().starts_with("video/")
        || is_video_ext(&f.src)
        || is_video_ext(&f.name)
}

/// Write downloaded image bytes to a temp file and load them as an SDL texture.
fn img_ext(url: &str) -> String {
    url.rsplit('/')
        .next()
        .and_then(|s| s.rsplit_once('.'))
        .map(|(_, e)| {
            e.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(4)
                .collect::<String>()
        })
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "img".into())
}

/// Temp file path under which downloaded bytes for this url are cached on disk.
fn img_temp_path(url: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join("chud-img");
    let _ = std::fs::create_dir_all(&dir);
    let ext = img_ext(url);
    let hash = format!(
        "{:x}",
        url.bytes()
            .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64))
    );
    (dir.join(format!("{}.{}", hash, ext)), ext)
}

/// Write downloaded image bytes to a temp file and load them as an SDL texture.
fn load_bytes_tex(
    tc: &TextureCreator<sdl3::video::WindowContext>,
    url: &str,
    bytes: &[u8],
) -> Option<Texture> {
    let (path, _) = img_temp_path(url);
    std::fs::write(&path, bytes).ok()?;
    tc.load_texture(&path).ok()
}

/// Make sure the given url has a PNG copy on disk (converting if needed) and return its path.
fn ensure_png(app: &App, url: &str) -> Result<std::path::PathBuf, String> {
    let (path, ext) = img_temp_path(url);
    if !path.exists() {
        return Err(tr(app.lang, "картинка ещё не загружена").into());
    }
    if ext.eq_ignore_ascii_case("png") {
        return Ok(path);
    }
    let dir = std::env::temp_dir().join("chud-img");
    let hash = path.file_stem().and_then(|s| s.to_str()).unwrap_or("img");
    let png_path = dir.join(format!("{}.png", hash));
    if png_path.exists() {
        return Ok(png_path);
    }
    let img = image::open(&path).map_err(|e| {
        tf(
            app.lang,
            "не удалось открыть картинку: {e}",
            &[("e", &e.to_string())],
        )
    })?;
    img.save(&png_path).map_err(|e| {
        tf(
            app.lang,
            "не удалось перекодировать в PNG: {e}",
            &[("e", &e.to_string())],
        )
    })?;
    Ok(png_path)
}

/// Copy the image currently shown in the viewer to the X11 clipboard as image/png.
fn copy_current_image(app: &mut App) {
    let (url, video) = match app.viewer.as_ref().and_then(|v| v.items.get(v.idx)) {
        Some(it) => (it.url.clone(), it.video),
        None => return,
    };
    if video {
        app.status = tr(
            app.lang,
            "видео нельзя скопировать в буфер обмена — сохраните на диск (Y)",
        )
        .into();
        return;
    }
    app.request_image(&url);
    let png = match ensure_png(app, &url) {
        Ok(p) => p,
        Err(e) => {
            app.status = tf(app.lang, "буфер обмена: {e}", &[("e", &e)]);
            return;
        }
    };
    let res = std::process::Command::new("xclip")
        .args(["-selection", "clipboard", "-t", "image/png", "-i"])
        .arg(&png)
        .status();
    match res {
        Ok(st) if st.success() => {
            app.status = tr(app.lang, "картинка скопирована в буфер обмена (image/png)").into()
        }
        Ok(st) => {
            app.status = tf(
                app.lang,
                "xclip завершился с кодом {code}",
                &[("code", &format!("{:?}", st.code()))],
            )
        }
        Err(e) => {
            app.status = tf(
                app.lang,
                "не удалось запустить xclip: {e}",
                &[("e", &e.to_string())],
            )
        }
    }
}

/// Open the save-destination browser at `save_dir` (the folder is created if missing).
fn open_save_modal(app: &mut App) {
    if app
        .viewer
        .as_ref()
        .and_then(|v| v.items.get(v.idx))
        .is_none()
    {
        return;
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let raw = app.cfg.save_dir.trim();
    let mut dir = if raw.is_empty() {
        std::path::PathBuf::from(&home)
    } else {
        expand_home(raw)
    };
    if !dir.is_absolute() {
        if let Ok(cwd) = std::env::current_dir() {
            dir = cwd.join(dir);
        }
    }
    if !dir.is_dir() {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            app.status = tf(
                app.lang,
                "не удалось создать {dir}: {e}",
                &[("dir", &dir.display().to_string()), ("e", &e.to_string())],
            );
            return;
        }
    }
    app.save_modal = Some(SaveModal::new(dir));
}

/// Save the file currently shown in the viewer into the chosen folder.
fn save_current_image(app: &mut App, dir: &std::path::Path) {
    let item = match app.viewer.as_ref().and_then(|v| v.items.get(v.idx)) {
        Some(it) => (it.url.clone(), it.name.clone(), it.video),
        None => return,
    };
    let (url, display_name, video) = item;
    let (src, _) = img_temp_path(&url);
    if video {
        if src.exists() {
            save_ready_file(app, &url, &display_name, dir);
            return;
        }
        app.request_file(&url);
        app.save_after
            .insert(url.clone(), (display_name, dir.to_path_buf()));
        app.status = tr(app.lang, "скачиваю видео для сохранения…").into();
        return;
    }
    app.request_image(&url);
    if !src.exists() {
        app.status = tr(app.lang, "картинка ещё не загружена").into();
        return;
    }
    save_ready_file(app, &url, &display_name, dir);
}

/// Copy a cached file (image or video) into `dir` with a dedup suffix.
fn save_ready_file(app: &mut App, url: &str, display_name: &str, dir: &std::path::Path) {
    let (src, ext) = img_temp_path(url);
    if !src.exists() {
        app.status = tr(app.lang, "файл ещё не загружен").into();
        return;
    }
    let dir = dir.to_path_buf();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        app.status = tf(
            app.lang,
            "не удалось создать {dir}: {e}",
            &[("dir", &dir.display().to_string()), ("e", &e.to_string())],
        );
        return;
    }
    let mut fname: String = display_name
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == '\0' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if fname.trim().is_empty() {
        fname = "image".into();
    }
    if !fname.contains('.') {
        fname.push('.');
        fname.push_str(&ext);
    }
    let mut dst = dir.join(&fname);
    let mut n = 1;
    while dst.exists() && n < 1000 {
        let stem = std::path::Path::new(&fname)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image")
            .to_string();
        let e = std::path::Path::new(&fname)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or(&ext)
            .to_string();
        dst = dir.join(format!("{}-{}.{}", stem, n, e));
        n += 1;
    }
    match std::fs::copy(&src, &dst) {
        Ok(_) => {
            app.status = tf(
                app.lang,
                "сохранено: {path}",
                &[("path", &dst.display().to_string())],
            )
        }
        Err(e) => {
            app.status = tf(
                app.lang,
                "не удалось сохранить: {e}",
                &[("e", &e.to_string())],
            )
        }
    }
}

/// Stop the mpv process chud started (only its own child, never other mpv's).
fn stop_mpv(app: &mut App) {
    if let Some(mut c) = app.mpv.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    app.mpv_cur = None;
}

/// Spawn mpv in its own window for the downloaded video file.
/// Player name shown to the user: the command trimmed at the first whitespace.
fn player_display(cmd: &str) -> String {
    let t = cmd.trim();
    if t.is_empty() {
        return "mpv".into();
    }
    t.split_whitespace().next().unwrap_or("mpv").to_string()
}

/// Split the configured player command into program + arguments and substitute
/// `{file}` / `{name}`. Without a `{file}` placeholder the cached file path is
/// appended as the last argument (`mpv <file>` by default).
fn player_argv(cmd: &str, path: &std::path::Path, name: &str) -> (String, Vec<String>) {
    let raw = cmd.trim();
    let raw = if raw.is_empty() { "mpv" } else { raw };
    let p = path.to_string_lossy().to_string();
    let has_file = raw.contains("{file}");
    let mut parts: Vec<String> = Vec::new();
    for tok in raw.split_whitespace() {
        parts.push(tok.replace("{file}", &p).replace("{name}", name));
    }
    if parts.is_empty() {
        parts.push("mpv".into());
    }
    let prog = parts.remove(0);
    if !has_file {
        parts.push(p);
    }
    (prog, parts)
}

fn play_video(app: &mut App, url: &str, path: &std::path::Path, name: &str) {
    stop_mpv(app);
    let title = if name.is_empty() { "chud" } else { name };
    let (prog, args) = player_argv(&app.cfg.player_cmd, path, title);
    let res = std::process::Command::new(&prog).args(&args).spawn();
    match res {
        Ok(c) => {
            app.mpv = Some(c);
            app.mpv_cur = Some(url.to_string());
            app.status = tf(
                app.lang,
                "видео открыто в {player}: {name}",
                &[("player", &prog), ("name", title)],
            );
        }
        Err(e) => {
            app.status = tf(
                app.lang,
                "не удалось запустить плеер {player}: {e}",
                &[("player", &prog), ("e", &e.to_string())],
            );
        }
    }
}

/// Start loading whatever the viewer currently points at (thumbnail/image or video).
fn activate_viewer(app: &mut App) {
    let cur = match app.viewer.as_ref().and_then(|v| v.items.get(v.idx)) {
        Some(it) => it.clone(),
        None => return,
    };
    stop_mpv(app);
    app.video_want_play = None;
    if cur.video {
        // show the poster and wait for Space to download/play the video
        let thumb = if cur.thumb.is_empty() {
            cur.url.clone()
        } else {
            cur.thumb.clone()
        };
        app.request_image(&thumb);
    } else {
        app.request_image(&cur.url);
    }
}

/// Space / Enter on a video: play from cache, or download and then play.
fn request_play(app: &mut App) {
    let cur = match app.viewer.as_ref().and_then(|v| v.items.get(v.idx)) {
        Some(it) => it.clone(),
        None => return,
    };
    if !cur.video {
        return;
    }
    match app.files.get(&cur.url) {
        Some(FileState::Ready) => {
            let (path, _) = img_temp_path(&cur.url);
            play_video(app, &cur.url, &path, &cur.name);
        }
        Some(FileState::Running { .. }) => {
            app.video_want_play = Some(cur.url.clone());
            app.status = tr(app.lang, "видео ещё загружается…").into();
        }
        _ => {
            app.video_want_play = Some(cur.url.clone());
            app.request_file(&cur.url);
            if matches!(app.files.get(&cur.url), Some(FileState::Ready)) {
                let (path, _) = img_temp_path(&cur.url);
                play_video(app, &cur.url, &path, &cur.name);
            }
        }
    }
}

fn expand_home(p: &str) -> std::path::PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        std::path::PathBuf::from(home).join(rest)
    } else {
        std::path::PathBuf::from(p)
    }
}

// ---------- layout of a thread ----------

const THUMB_GAP: f32 = 6.0;

/// Aspect ratio of a file, from metadata when the board provides it.
fn file_aspect(f: &FileRef) -> f32 {
    if f.w > 0 && f.h > 0 {
        (f.w as f32 / f.h as f32).clamp(0.1, 10.0)
    } else {
        4.0 / 3.0
    }
}

// ---------- span-aware post body layout ----------

/// How a run of post text is drawn: plain, greentext quote, link, spoiler or a
/// clickable `>>no` reference to another post.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SegKind {
    Text,
    Quote,
    Link,
    Spoiler,
    PostRef,
}

const POST_REF_BG: f32 = 0.18;

#[derive(Clone, Debug)]
struct BodySeg {
    x: f32,
    w: f32,
    text: String,
    kind: SegKind,
    /// referenced post number for `SegKind::PostRef`, 0 otherwise
    no: u64,
}

#[derive(Clone, Debug)]
struct BodyLine {
    y: f32,
    segs: Vec<BodySeg>,
}

/// A post body wrapped into lines with per-span kinds and the rectangles of its
/// `>>no` references (coordinates relative to the body's top-left corner).
#[derive(Clone, Debug, Default)]
struct BodyLayout {
    lines: Vec<BodyLine>,
    h: f32,
}

fn span_priority(k: SpanKind) -> u8 {
    match k {
        SpanKind::PostRef => 4,
        SpanKind::Link => 3,
        SpanKind::Spoiler => 2,
        SpanKind::Quote => 1,
    }
}

fn seg_kind(k: SpanKind) -> SegKind {
    match k {
        SpanKind::PostRef => SegKind::PostRef,
        SpanKind::Link => SegKind::Link,
        SpanKind::Spoiler => SegKind::Spoiler,
        SpanKind::Quote => SegKind::Quote,
    }
}

/// Foreground colour of a text run for the current theme.
fn seg_color(theme: Theme, kind: SegKind) -> u32 {
    match kind {
        SegKind::Text => theme.text,
        SegKind::Quote => mix(theme.text, theme.main, 0.4),
        SegKind::Link => theme.main,
        SegKind::Spoiler => theme.sub,
        SegKind::PostRef => theme.main,
    }
}

fn measure_cached(
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    s: &str,
    cache: &mut HashMap<String, f32>,
) -> f32 {
    if let Some(w) = cache.get(s) {
        return *w;
    }
    let w = engine
        .create_text(font, s)
        .ok()
        .map(|t| t.size().0 as f32)
        .unwrap_or(0.0);
    cache.insert(s.to_string(), w);
    w
}

/// Wrap `text` into lines no wider than `wrap_w`, keeping the byte spans
/// (`>>no`, links, quotes, spoilers) tagged with their kind.
fn build_body_layout(
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    text: &str,
    spans: &[Span],
    wrap_w: f32,
    line_h: f32,
) -> BodyLayout {
    let wrap_w = wrap_w.max(40.0);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut kinds: Vec<SegKind> = vec![SegKind::Text; chars.len()];
    let mut prio: Vec<u8> = vec![0; chars.len()];
    for sp in spans {
        let a = chars.partition_point(|(b, _)| *b < sp.start);
        let b = chars.partition_point(|(b, _)| *b < sp.end);
        let p = span_priority(sp.kind);
        for k in a..b.min(chars.len()) {
            if p > prio[k] {
                prio[k] = p;
                kinds[k] = seg_kind(sp.kind);
            }
        }
    }
    let mut cache: HashMap<String, f32> = HashMap::new();
    let space_w = measure_cached(engine, font, " ", &mut cache);

    // Raw atoms of a line: (text, kind, width)
    type Atom = (String, SegKind, f32);
    let mut lines: Vec<Vec<Atom>> = Vec::new();
    let mut cur: Vec<Atom> = Vec::new();
    let mut cur_w = 0.0f32;
    let flush = |cur: &mut Vec<Atom>, lines: &mut Vec<Vec<Atom>>| {
        while matches!(cur.last(), Some((s, _, _)) if s == " ") {
            cur.pop();
        }
        lines.push(std::mem::take(cur));
    };
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i].1;
        if ch == '\n' {
            flush(&mut cur, &mut lines);
            cur_w = 0.0;
            i += 1;
            continue;
        }
        if ch == ' ' {
            if !cur.is_empty() {
                cur.push((" ".to_string(), SegKind::Text, space_w));
                cur_w += space_w;
            }
            i += 1;
            continue;
        }
        // a word: run of non-space, non-newline characters
        let start = i;
        while i < chars.len() && chars[i].1 != ' ' && chars[i].1 != '\n' {
            i += 1;
        }
        let kind = kinds[start];
        let word: String = chars[start..i].iter().map(|(_, c)| *c).collect();
        let w = measure_cached(engine, font, &word, &mut cache);
        if w <= wrap_w {
            if !cur.is_empty() && cur_w + w > wrap_w {
                flush(&mut cur, &mut lines);
                cur_w = 0.0;
            }
            cur.push((word, kind, w));
            cur_w += w;
        } else {
            // a word wider than the line: hard-break it character by character
            let mut piece = String::new();
            let mut pw = 0.0f32;
            for c in word.chars() {
                let mut cand = piece.clone();
                cand.push(c);
                let cw = measure_cached(engine, font, &cand, &mut cache);
                if !piece.is_empty() && (cur_w + pw + cw > wrap_w || pw + cw > wrap_w) {
                    cur.push((std::mem::take(&mut piece), kind, pw));
                    flush(&mut cur, &mut lines);
                    cur_w = 0.0;
                }
                piece.push(c);
                pw = cw;
            }
            if !piece.is_empty() {
                cur.push((piece, kind, pw));
                cur_w += pw;
            }
        }
    }
    if !cur.is_empty() {
        flush(&mut cur, &mut lines);
    }

    let mut out_lines: Vec<BodyLine> = Vec::with_capacity(lines.len());
    for (li, atoms) in lines.into_iter().enumerate() {
        let y = li as f32 * line_h;
        // merge adjacent atoms of the same kind into one run
        let mut runs: Vec<(String, SegKind)> = Vec::new();
        for (s, k, _) in atoms {
            match runs.last_mut() {
                Some((prev, pk)) if *pk == k => prev.push_str(&s),
                _ => runs.push((s, k)),
            }
        }
        let mut segs = Vec::with_capacity(runs.len());
        let mut x = 0.0f32;
        for (s, k) in runs {
            let w = measure_cached(engine, font, &s, &mut cache);
            let no = if k == SegKind::PostRef {
                s.trim_start_matches('>').trim().parse::<u64>().unwrap_or(0)
            } else {
                0
            };
            segs.push(BodySeg {
                x,
                w,
                text: s,
                kind: k,
                no,
            });
            x += w;
        }
        out_lines.push(BodyLine { y, segs });
    }
    let h = out_lines.len() as f32 * line_h;
    BodyLayout {
        lines: out_lines,
        h,
    }
}

/// Draw a laid-out post body through the text pool; returns the `>>no` hit
/// boxes in screen coordinates for the lines inside `clip` = (x, y, w, h).
#[allow(clippy::too_many_arguments)]
fn draw_body(
    texts: &mut Pool,
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    canvas: &mut WindowCanvas,
    layout: &BodyLayout,
    ox: f32,
    oy: f32,
    theme: Theme,
    line_h: f32,
    clip: (f32, f32, f32, f32),
) -> Vec<(f32, f32, f32, f32, u64)> {
    let mut hits = Vec::new();
    for line in &layout.lines {
        let ly = oy + line.y;
        if ly + line_h < clip.1 || ly > clip.1 + clip.3 {
            continue;
        }
        for seg in &line.segs {
            let sx = ox + seg.x;
            if seg.kind == SegKind::PostRef {
                canvas.set_blend_mode(BlendMode::Blend);
                canvas.set_draw_color(col_a(mix(theme.bg, theme.main, POST_REF_BG), 255));
                let _ = canvas.fill_rect(FRect::new(sx - 1.0, ly, seg.w + 2.0, line_h));
                canvas.set_blend_mode(BlendMode::None);
                canvas.set_draw_color(col_a(theme.main, 220));
                let _ = canvas.fill_rect(FRect::new(sx, ly + line_h - 2.0, seg.w, 1.0));
                if seg.no > 0 {
                    hits.push((sx, ly, seg.w, line_h, seg.no));
                }
            }
            texts.put(
                engine,
                font,
                &seg.text,
                sx,
                ly,
                seg_color(theme, seg.kind),
                -1,
            );
        }
    }
    hits
}

/// Lay out the thumbnails of all files of one post as a wrapped grid.
/// Returns cell offsets (dx, dy, w, h) relative to the content origin plus the
/// total grid height (0 when the post has no files).
fn thumb_grid(files: &[FileRef], avail_w: f32) -> (Vec<(f32, f32, f32, f32)>, f32) {
    let mut cells = Vec::with_capacity(files.len());
    if files.is_empty() {
        return (cells, 0.0);
    }
    let avail = avail_w.max(60.0);
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    for f in files {
        let tw = (THUMB_H * file_aspect(f)).min(420.0).min(avail).max(30.0);
        if x > 0.0 && x + tw > avail {
            x = 0.0;
            y += THUMB_H + THUMB_GAP;
        }
        cells.push((x, y, tw, THUMB_H));
        x += tw + THUMB_GAP;
    }
    (cells, y + THUMB_H)
}

fn rebuild_thread_view(app: &mut App, engine: &ttf::TextEngine, fonts: &Fonts, width: i32) {
    let th = match &app.thread {
        Some(t) => t,
        None => {
            app.tv = None;
            return;
        }
    };
    let wrap = (width - 28).max(120);
    let line_h = fonts.body.height().max(12) as f32;
    let mut slots = Vec::new();
    let mut metas = Vec::new();
    let mut ys = Vec::new();
    let mut hs = Vec::new();
    let meta_w = (width as f32 - 20.0).max(60.0);
    let mut y = 0.0f32;
    for p in &th.posts {
        ys.push(y);
        metas.push(fit_text_local(engine, &fonts.small, &post_meta(p), meta_w));
        let layout = build_body_layout(engine, &fonts.body, &p.text, &p.spans, wrap as f32, line_h);
        let bh = layout.h;
        let mut h = app.post_head_h() + bh;
        let (_, grid_h) = thumb_grid(&p.files, (wrap - 12) as f32);
        if grid_h > 0.0 {
            h += grid_h + 10.0;
        }
        h += 10.0;
        slots.push(PostSlot { layout, body_h: bh });
        hs.push(h);
        y += h;
    }
    app.tv = Some(ThreadView {
        no: th.no,
        board: th.board.clone(),
        width,
        theme: app.theme_idx,
        slots,
        metas,
        ys,
        hs,
        total: y,
    });
    app.tv_dirty = false;
}

// ---------- drawing ----------

/// fit_text without borrowing `app` (measures with a scratch TextEngine text).
fn fit_text_local(engine: &ttf::TextEngine, font: &ttf::Font, s: &str, max_w: f32) -> String {
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cand: Vec<char> = clean.chars().collect();
    loop {
        let cur: String = cand.iter().collect();
        let w = engine
            .create_text(font, &cur)
            .ok()
            .map(|t| t.size().0 as f32)
            .unwrap_or(0.0);
        if w <= max_w || cand.is_empty() {
            return cur;
        }
        cand.pop();
        if cand.is_empty() {
            return String::new();
        }
        cand.pop();
        if cand.is_empty() {
            return "…".to_string();
        }
        cand.push('…');
    }
}

/// Truncate `s` to fit within `max_w` pixels of `font`, appending an ellipsis.
/// Newlines are collapsed to spaces so a single line can never spill over rows.
fn fit_text(
    app: &mut App,
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    s: &str,
    max_w: f32,
) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (w, _) = app
        .texts
        .put(engine, font, &flat, -10000.0, -10000.0, 0, -1);
    if (w as f32) <= max_w {
        return flat;
    }
    let mut out = String::new();
    for ch in flat.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        cand.push('…');
        let (cw, _) = app
            .texts
            .put(engine, font, &cand, -10000.0, -10000.0, 0, -1);
        if (cw as f32) > max_w {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        out.push('…');
    } else {
        out.push('…');
    }
    out
}

/// Meta line of a post: ">>no  name  date  [capcode]  [N file(s)]".
fn post_meta(p: &Post) -> String {
    let mut meta = format!(
        ">>{}  {}",
        p.no,
        if p.name.is_empty() {
            "Anonymous"
        } else {
            &p.name
        }
    );
    if !p.date.is_empty() {
        meta.push_str(&format!("  {}", p.date));
    }
    if let Some(c) = &p.capcode {
        if !c.is_empty() {
            meta.push_str(&format!("  [{}]", c));
        }
    }
    if !p.files.is_empty() {
        meta.push_str(&format!("  [{} file(s)]", p.files.len()));
    }
    meta
}

fn draw_sites(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    let lang = app.lang;
    let row = app.site_row();
    let name_dy = ((row - app.m_bold) * 0.5).max(2.0);
    let det_dy = ((row - app.m_small) * 0.5).max(2.0);
    let sel_y = app.site_idx as f32 * row;
    adjust_scroll(&mut app.list_scroll, sel_y, row, h);
    let scroll = app.list_scroll;
    let items: Vec<(String, String, String)> = app
        .site_names
        .iter()
        .map(|n| {
            let cfg = app.cfg.sites.get(n);
            let host = cfg
                .map(|c| {
                    c.base
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .trim_end_matches('/')
                        .to_string()
                })
                .unwrap_or_default();
            let mut flags = Vec::new();
            if let Some(c) = cfg {
                flags.push(c.kind.clone());
                if c.need_proxy {
                    flags.push(tr(lang, "прокси").to_string());
                }
                if c.need_cookie {
                    flags.push(tr(lang, "куки Firefox").to_string());
                }
            }
            (n.clone(), host, flags.join(" · "))
        })
        .collect();
    app.texts.begin();
    for (i, (name, host, flags)) in items.iter().enumerate() {
        let y = y0 - scroll + i as f32 * row;
        if y + row < y0 || y > y0 + h {
            continue;
        }
        let selected = i == app.site_idx;
        let (nw, _) = app.texts.put(
            engine,
            &fonts.bold,
            name,
            x + 14.0,
            y + name_dy,
            if selected { theme.main } else { theme.text },
            -1,
        );
        let mut detail: String = format!("/{} — {}", host, flags).chars().take(54).collect();
        if detail.ends_with(" · ") {
            detail.truncate(detail.len() - 3);
        }
        let avail = (w - 24.0 - nw as f32 - 8.0).max(0.0);
        if avail > 12.0 {
            let mut d: String = detail.clone();
            while d.chars().count() > 1 {
                let (dw, _) =
                    app.texts
                        .put(engine, &fonts.small, &d, -10000.0, -10000.0, theme.sub, -1);
                if (dw as f32) <= avail {
                    break;
                }
                d.pop();
            }
            if d != detail {
                d.pop();
                d.push('…');
            }
            app.texts.put(
                engine,
                &fonts.small,
                &d,
                x + 24.0 + nw as f32,
                y + det_dy,
                if selected { theme.text } else { theme.sub },
                -1,
            );
        }
    }
}

fn draw_boards(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    let row = app.board_row();
    let ty = ((row - app.m_body) * 0.5).max(1.0);
    let view_h = h;
    // keep selection visible
    let sel_y = app.board_idx as f32 * row;
    adjust_scroll(&mut app.list_scroll, sel_y, row, view_h);
    let scroll = app.list_scroll;
    app.texts.begin();
    for i in 0..app.boards.len() {
        let y = y0 - scroll + i as f32 * row;
        if y + row < y0 || y > y0 + h {
            continue;
        }
        let selected = i == app.board_idx && app.focus == Focus::List;
        let uri = app.boards[i].uri.clone();
        let btitle = app.boards[i].title.clone();
        let label = format!("/{}/", uri);
        let (lw, _) = app.texts.put(
            engine,
            &fonts.body,
            &label,
            x + 10.0,
            y + ty,
            theme.text,
            -1,
        );
        let title_x = x + 10.0 + lw as f32 + 8.0;
        let title_avail = (w - (title_x - x) - 12.0).max(24.0);
        let title = fit_text(app, engine, &fonts.body, &btitle, title_avail);
        app.texts.put(
            engine,
            &fonts.body,
            &title,
            title_x,
            y + ty,
            if selected { theme.main } else { theme.sub },
            -1,
        );
    }
}

fn draw_boards_msg(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    let lang = app.lang;
    let cx = x + 24.0;
    let mut y = y0 + 24.0;
    app.texts.begin();
    let (head, head_col) = if let Some(e) = app.load_err.clone() {
        (
            tf(lang, "не удалось загрузить список борд: {e}", &[("e", &e)]),
            theme.main,
        )
    } else {
        (
            tf(
                lang,
                "загружаю список борд сайта {site}…",
                &[("site", &app.site)],
            ),
            theme.text,
        )
    };
    let (_, hh) = app
        .texts
        .put(engine, &fonts.bold, &head, cx, y, head_col, (w as i32) - 48);
    y += hh as f32 + 10.0;
    let tips = if app.load_err.is_some() {
        tr(
            lang,
            "Проверьте прокси и профиль Firefox (s — настройки), затем r — повторить загрузку.\nb — список борд сайта, :set site <site> — сменить сайт, ? — хоткеи и команды.",
        )
    } else {
        tr(
            lang,
            "Обычно это занимает пару секунд. :set site <site> — сменить сайт, ? — хоткеи и команды.",
        )
    };
    app.texts.put(
        engine,
        &fonts.small,
        tips,
        cx,
        y,
        theme.sub,
        (w as i32) - 48,
    );
}

const HELP_KEYS: &[(&str, &str)] = &[
    (
        "j / k  или  ↓ / ↑",
        "вниз / вверх по элементам (сайты, борды, треды, посты)",
    ),
    ("gg / G", "в начало / в конец списка или треда"),
    (
        "Ctrl-D / Ctrl-U",
        "на полстраницы вниз / вверх (в треде и списках)",
    ),
    (
        "Enter / o",
        "сайт → борды; борда → каталог; тред → открыть тред; в треде и модалке поста — вложения и ответы поста: файлы и ссылки >>no (при нескольких — список, при выборе — превью; ссылка открывает пост)",
    ),
    (
        "i",
        "написать пост во внешнем редакторе (editor_cmd): в треде — ответ, в каталоге/борде — новый тред; file://... в тексте прикрепляет файл, :send отправляет, :cancel или удаление файла отменяет; на dvach в окне показана капча, её номера вписываются в строку :captcha (1-8, -1 — такой фигуры нет среди иконок), на lainchan капчи нет; отправка поддерживается на dvach и lainchan",
    ),
    (
        "y",
        "скопировать ссылку: на тред (в каталоге — на выбранный тред) или на пост в открытой модалке поста",
    ),
    (
        "h / Esc / Backspace",
        "назад: тред → список тредов → список борд → список сайтов",
    ),
    ("Tab", "переключить фокус: список ↔ тред (широкое окно)"),
    ("b", "к списку сайтов (первый экран)"),
    ("r", "обновить (борды / каталог / тред)"),
    ("T / Shift-T", "следующая / предыдущая тема"),
    (
        "s",
        "настройки: site, theme, font и lang (списки с предпросмотром), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
    ),
    (
        "?  или  :help",
        "эта справка (закрыть — Esc, q или ?; прокрутка — j/k, PgDn/PgUp)",
    ),
    ("q", "выход"),
];

const HELP_CMDS: &[(&str, &str)] = &[
    (":q", "выход"),
    (":help", "эта справка"),
    (
        ":copy",
        "скопировать открытую картинку в буфер обмена (то же, что y)",
    ),
    (
        ":save",
        "выбрать папку и сохранить открытую картинку или видео (то же, что Y)",
    ),
    (
        ":theme <имя>",
        "сменить тему, напр. :theme nord (список — в src/theme.rs)",
    ),
    (
        ":set site <site>",
        "сайт: dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
    ),
    (
        ":set proxy <url>",
        "SOCKS-прокси, напр. socks5h://127.0.0.1:9050; пусто — без прокси",
    ),
    (
        ":set ffprofile <dir>",
        "папка профиля Firefox с cookies.sqlite",
    ),
    (":set ua <строка>", "User-Agent"),
    (
        ":set save_dir <dir>",
        "стартовая папка для выбора места сохранения по Y / :save (по умолчанию ~/Pictures/chud)",
    ),
    (
        ":set proxy_all on|off",
        "on — все сайты через прокси, off — только proxy_sites и need_proxy",
    ),
    (
        ":set proxy_sites <a,b>",
        "какие сайты дополнительно пускать через прокси (пусто/none — очистить)",
    ),
    (
        ":set player_cmd <cmd>",
        "команда плеера для видео (по умолчанию mpv); путь к файлу дописывается в конец, поддерживаются {file} и {name}",
    ),
    (
        ":set editor_cmd <cmd>",
        "команда редактора для постов (пусто — $VISUAL, затем $EDITOR, иначе vi); путь к временному файлу дописывается в конец или подставляется вместо {file}",
    ),
    (
        ":set font <имя>",
        "шрифт по имени семейства или пути к файлу (пусто — по умолчанию)",
    ),
    (":set lang <код>", "язык интерфейса: ru, en, de, es, fr, zh"),
];

const HELP_IMG_KEYS: &[(&str, &str)] = &[
    ("n / p  или  j / k", "следующая / предыдущая картинка треда"),
    (
        "y  или  :copy",
        "скопировать картинку в буфер обмена (image/png)",
    ),
    (
        "Y  или  :save",
        "сохранить картинку или видео: открывается список папок, начиная с save_dir (Space — войти в папку, Enter — сохранить в выбранную, Esc — отмена); для видео файл берётся из кэша, без повторной загрузки",
    ),
    (
        "Space / Enter (видео)",
        "проиграть видео командой плеера (player_cmd, по умолчанию mpv): файл скачивается в кэш (если ещё не скачан), затем открывается в плеере",
    ),
    ("Esc / q", "закрыть просмотр; запущенный плеер при этом останавливается"),
];

fn draw_help(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    // dim backdrop (semi-transparent)
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.35), 190));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_blend_mode(BlendMode::None);

    // responsive panel geometry
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(980.0).max(260.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let vm = (h * 0.05).clamp(8.0, 40.0);
    let ph = (h - vm * 2.0).max(120.0);
    let py = ((h - ph) / 2.0).max(0.0);

    // panel background (semi-transparent) + border
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.65), 246));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    let pad = (pw * 0.03).clamp(10.0, 20.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);

    let lang = app.lang;
    app.texts.begin();
    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        tr(lang, "Справка: хоткеи и команды"),
        cx,
        py + 10.0,
        theme.main,
        inner_w as i32,
    );
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let view_y = head_bottom + 8.0;
    let hint_h = 22.0;
    let view_h = (py + ph - view_y - pad - hint_h).max(40.0);

    // column widths adapt to panel width
    let key_col = (inner_w * 0.30).clamp(88.0, 250.0);
    let desc_w = (inner_w - key_col).max(70.0) as i32;
    let key_w = (key_col - 10.0).max(60.0) as i32;

    enum Ent<'a> {
        Head(&'a str),
        Row(&'a str, &'a str),
    }
    let mut entries: Vec<Ent> = Vec::new();
    entries.push(Ent::Head(tr(lang, "Горячие клавиши")));
    for (k, d) in HELP_KEYS {
        entries.push(Ent::Row(tr(lang, k), tr(lang, d)));
    }
    entries.push(Ent::Head(tr(lang, "Просмотр картинок (в треде)")));
    for (k, d) in HELP_IMG_KEYS {
        entries.push(Ent::Row(tr(lang, k), tr(lang, d)));
    }
    entries.push(Ent::Head(tr(lang, "Команды (вводятся после  :)")));
    for (k, d) in HELP_CMDS {
        entries.push(Ent::Row(tr(lang, k), tr(lang, d)));
    }

    // measure pass (draws offscreen)
    app.texts.begin();
    let mut pos: Vec<(f32, f32)> = Vec::with_capacity(entries.len());
    let mut y = 0.0f32;
    for e in &entries {
        match e {
            Ent::Head(t) => {
                let (_, hh) = app.texts.put(
                    engine,
                    &fonts.body,
                    t,
                    -20000.0,
                    -20000.0,
                    theme.main,
                    inner_w as i32,
                );
                let rh = hh as f32 + 5.0;
                pos.push((y, rh));
                y += rh;
            }
            Ent::Row(k, d) => {
                let (_, kh) = app.texts.put(
                    engine,
                    &fonts.body,
                    k,
                    -20000.0,
                    -20000.0,
                    theme.text,
                    key_w,
                );
                let (_, dh) = app.texts.put(
                    engine,
                    &fonts.small,
                    d,
                    -20000.0,
                    -20000.0,
                    theme.sub,
                    desc_w,
                );
                let rh = (kh as f32).max(dh as f32) + 4.0;
                pos.push((y, rh));
                y += rh;
            }
        }
    }
    let content_h = y;
    let max_scroll = (content_h - view_h).max(0.0);
    app.help_scroll = app.help_scroll.clamp(0.0, max_scroll);
    let scroll = app.help_scroll;

    // draw pass inside clipped content area
    canvas.set_clip_rect(Some(Rect::new(
        px as i32 + 2,
        view_y as i32,
        (pw - 4.0) as u32,
        view_h as u32,
    )));
    app.texts.begin();
    for (e, (ry, rh)) in entries.iter().zip(pos.iter()) {
        let yy = view_y - scroll + *ry;
        if yy + *rh < view_y - 2.0 || yy > view_y + view_h + 2.0 {
            continue;
        }
        match e {
            Ent::Head(t) => {
                app.texts
                    .put(engine, &fonts.body, t, cx, yy, theme.main, -1);
            }
            Ent::Row(k, d) => {
                app.texts
                    .put(engine, &fonts.body, k, cx, yy, theme.text, key_w);
                app.texts.put(
                    engine,
                    &fonts.small,
                    d,
                    cx + key_col,
                    yy + 2.0,
                    theme.sub,
                    desc_w,
                );
            }
        }
    }
    canvas.set_clip_rect(None);

    // scroll hint / indicator inside panel bottom
    let hint = if max_scroll > 0.0 {
        tf(
            lang,
            "j/k, PgDn/PgUp — прокрутка {pct}% · Esc — закрыть",
            &[(
                "pct",
                &format!("{:.0}", (scroll / max_scroll * 100.0).round()),
            )],
        )
    } else {
        tr(lang, "Esc — закрыть").to_string()
    };
    let hw = measure_text(app, engine, &fonts.small, &hint, (inner_w as i32).min(600));
    app.texts.put(
        engine,
        &fonts.small,
        &hint,
        px + pw - pad - hw.0 as f32,
        py + ph - pad - hw.1 as f32,
        theme.sub,
        -1,
    );
}

/// Measure a (possibly wrapped) text without drawing it visibly; returns (w, h).
fn measure_text(
    app: &mut App,
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    s: &str,
    wrap: i32,
) -> (u32, u32) {
    app.texts.put(engine, font, s, -20000.0, -20000.0, 0, wrap)
}

/// Draw text with a 1.5px outline in a contrasting colour (for overlays over images).
fn draw_outlined(
    app: &mut App,
    engine: &ttf::TextEngine,
    font: &ttf::Font,
    s: &str,
    x: f32,
    y: f32,
    fg: u32,
    outline: u32,
) {
    for (dx, dy) in [
        (-1.5, -1.5),
        (0.0, -1.5),
        (1.5, -1.5),
        (-1.5, 0.0),
        (1.5, 0.0),
        (-1.5, 1.5),
        (0.0, 1.5),
        (1.5, 1.5),
    ] {
        app.texts.put(engine, font, s, x + dx, y + dy, outline, -1);
    }
    app.texts.put(engine, font, s, x, y, fg, -1);
}

fn draw_viewer(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    let lang = app.lang;
    let (idx, n, name, meta, url, thumb) = match &app.viewer {
        Some(v) => match v.items.get(v.idx) {
            Some(it) => (
                v.idx,
                v.items.len(),
                it.name.clone(),
                it.meta.clone(),
                it.url.clone(),
                it.thumb.clone(),
            ),
            None => return,
        },
        None => return,
    };
    // dim backdrop
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.55), 215));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_blend_mode(BlendMode::None);

    let cap_h = 34.0;
    let avail_w = (w - 40.0).max(60.0);
    let avail_h = (h - cap_h - 40.0).max(60.0);

    let cur_video = app
        .viewer
        .as_ref()
        .and_then(|v| v.items.get(v.idx))
        .map(|i| i.video)
        .unwrap_or(false);
    let tex_key: &str = if cur_video && !thumb.is_empty() {
        thumb.as_str()
    } else {
        url.as_str()
    };
    if let Some(tex) = app.images.get(tex_key) {
        let q = tex.query();
        let (iw, ih) = (q.width.max(1) as f32, q.height.max(1) as f32);
        let scale = (avail_w / iw).min(avail_h / ih);
        let dw = (iw * scale).max(1.0);
        let dh = (ih * scale).max(1.0);
        let dx = (w - dw) / 2.0;
        let dy = ((h - cap_h - dh) / 2.0).max(8.0);
        let _ = canvas.copy(tex, None, FRect::new(dx, dy, dw, dh));
    } else {
        let msg: String = if cur_video && thumb.is_empty() {
            match app.files.get(&url) {
                Some(FileState::Running { got, total }) => {
                    let mb = format!("{:.1}", *got as f32 / 1_048_576.0);
                    match total {
                        Some(t) if *t > 0 => {
                            let pct = ((*got as f64 / *t as f64) * 100.0).round() as i64;
                            tf(
                                lang,
                                "загружаю видео… {pct}% ({mb} МБ)",
                                &[("pct", &pct.to_string()), ("mb", &mb)],
                            )
                        }
                        _ => tf(lang, "загружаю видео… {mb} МБ", &[("mb", &mb)]),
                    }
                }
                Some(FileState::Ready) => {
                    let pl = player_display(&app.cfg.player_cmd);
                    if app.mpv_cur.as_deref() == Some(url.as_str()) {
                        tf(lang, "видео воспроизводится в {player}", &[("player", &pl)])
                    } else {
                        tf(
                            lang,
                            "видео готово — Enter открывает {player}",
                            &[("player", &pl)],
                        )
                    }
                }
                Some(FileState::Failed(e)) => {
                    let short: String = e.chars().take(100).collect();
                    tf(lang, "ошибка видео: {e}", &[("e", &short)])
                }
                None => tr(lang, "видео: нажмите Enter, чтобы загрузить").to_string(),
            }
        } else {
            tr(lang, "загружаю картинку…").to_string()
        };
        let (mw, mh) = measure_text(app, engine, &fonts.body, &msg, (w as i32) - 60);
        app.texts.put(
            engine,
            &fonts.body,
            &msg,
            ((w - mw as f32) / 2.0).max(10.0),
            (h - mh as f32) / 2.0,
            theme.text,
            (w as i32) - 60,
        );
    }

    // video overlay: hint over the poster, outlined opposite to the text colour
    if cur_video {
        let fg = theme.text;
        let outline = if theme::luminance(fg) > 0.5 {
            0x000000
        } else {
            0xffffff
        };
        let pname = player_display(&app.cfg.player_cmd);
        let hint = tf(
            lang,
            "[нажмите space, чтобы проиграть через {cmd}]",
            &[("cmd", &pname)],
        );
        let (mw, mh) = measure_text(app, engine, &fonts.body, &hint, -1);
        let hx = ((w - mw as f32) / 2.0).max(8.0);
        // leave room below for the status toast drawn above the caption bar
        let hy = (h - cap_h - mh as f32 - 16.0 - 46.0).max(8.0);
        draw_outlined(app, engine, &fonts.body, &hint, hx, hy, fg, outline);
        let extra: Option<String> = match app.files.get(&url) {
            Some(FileState::Running { got, total }) => {
                let mb = format!("{:.1}", *got as f32 / 1_048_576.0);
                Some(match total {
                    Some(t) if *t > 0 => {
                        let pct = ((*got as f64 / *t as f64) * 100.0).round() as i64;
                        tf(
                            lang,
                            "загружаю видео… {pct}% ({mb} МБ)",
                            &[("pct", &pct.to_string()), ("mb", &mb)],
                        )
                    }
                    _ => tf(lang, "загружаю видео… {mb} МБ", &[("mb", &mb)]),
                })
            }
            Some(FileState::Failed(e)) => {
                let short: String = e.chars().take(80).collect();
                Some(tf(lang, "ошибка видео: {e}", &[("e", &short)]))
            }
            Some(FileState::Ready) if app.mpv_cur.as_deref() == Some(url.as_str()) => Some(tf(
                lang,
                "видео воспроизводится в {player}",
                &[("player", &player_display(&app.cfg.player_cmd))],
            )),
            _ => None,
        };
        if let Some(line) = extra {
            let (ew, eh) = measure_text(app, engine, &fonts.small, &line, -1);
            let ex = ((w - ew as f32) / 2.0).max(8.0);
            let ey = (hy - eh as f32 - 6.0).max(8.0);
            draw_outlined(app, engine, &fonts.small, &line, ex, ey, fg, outline);
        }
    }

    // caption bar
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.7), 235));
    let _ = canvas.fill_rect(FRect::new(0.0, h - cap_h, w, cap_h));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(0.0, h - cap_h, w, 1.0));

    let cap_y = h - cap_h + 9.0;
    if let Some(cmd) = app.cmdline.clone() {
        let s = format!(":{}", cmd);
        app.texts
            .put(engine, &fonts.small, &s, 12.0, cap_y, theme.main, -1);
        return;
    }
    let full = if cur_video {
        if meta.is_empty() {
            tr(lang, "Space — проиграть · Y — сохранить · Esc").to_string()
        } else {
            tf(
                lang,
                "{meta} · Space — проиграть · Y — сохранить · Esc",
                &[("meta", &meta)],
            )
        }
    } else if meta.is_empty() {
        tr(lang, "n/p · y — копировать · Y — сохранить · Esc").to_string()
    } else {
        tf(
            lang,
            "{meta} · n/p · y — копировать · Y — сохранить · Esc",
            &[("meta", &meta)],
        )
    };
    // shorten the right hint until it fits next to the caption
    let last = tr(lang, "Esc — закрыть");
    let mut right = String::new();
    let mut rw: u32 = 0;
    let mut cands: Vec<&str> = vec![full.as_str()];
    if cur_video {
        cands.push(tr(lang, "Space — проиграть · Y — сохранить · Esc"));
        cands.push(tr(lang, "Y — сохранить · Esc"));
    } else {
        cands.push(tr(lang, "n/p · y копир. · Y сохр. · Esc"));
        cands.push(tr(lang, "y копир. · Y сохр. · Esc"));
        cands.push(tr(lang, "Y — сохранить · Esc"));
    }
    cands.push(last);
    for cand in cands {
        let (w_, _) = measure_text(app, engine, &fonts.small, cand, -1);
        right = cand.to_string();
        rw = w_;
        if (w_ as f32) <= w * 0.62 || cand == last {
            break;
        }
    }
    let left = format!("{} / {}  ·  {}", idx + 1, n, name);
    let max_left = (w - rw as f32 - 36.0).max(60.0);
    let mut left: String = left;
    while left.chars().count() > 6 {
        let (lw, _) = measure_text(app, engine, &fonts.small, &left, -1);
        if (lw as f32) <= max_left {
            break;
        }
        left.pop();
    }
    if left.ends_with(' ') {
        left.pop();
    }
    app.texts
        .put(engine, &fonts.small, &left, 12.0, cap_y, theme.text, -1);
    if (rw as f32) < w - 60.0 {
        app.texts.put(
            engine,
            &fonts.small,
            &right,
            w - rw as f32 - 12.0,
            cap_y,
            theme.sub,
            -1,
        );
    }
    // toast with the last status message (the footer is hidden under the viewer)
    if !app.status.is_empty() {
        let msg = app.status.clone();
        let (mw, mh) = measure_text(app, engine, &fonts.small, &msg, (w as i32) - 40);
        let bw = (mw as f32 + 24.0).min(w - 16.0);
        let bh = mh as f32 + 12.0;
        let bx = (w - bw) / 2.0;
        let by = h - cap_h - bh - 10.0;
        canvas.set_blend_mode(BlendMode::Blend);
        canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.45), 252));
        let _ = canvas.fill_rect(FRect::new(bx, by, bw, bh));
        canvas.set_blend_mode(BlendMode::None);
        canvas.set_draw_color(col_a(theme.main, 255));
        let _ = canvas.fill_rect(FRect::new(bx, by, bw, 1.0));
        app.texts.put(
            engine,
            &fonts.small,
            &msg,
            bx + 12.0,
            by + 6.0,
            theme.text,
            (w as i32) - 64,
        );
    }
}

fn adjust_scroll(scroll: &mut f32, item_y: f32, item_h: f32, view_h: f32) {
    if item_y < *scroll {
        *scroll = item_y;
    }
    if item_y + item_h > *scroll + view_h - 4.0 {
        *scroll = item_y + item_h - view_h + 4.0;
    }
    if *scroll < 0.0 {
        *scroll = 0.0;
    }
}

fn draw_catalog(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    let row = app.cat_row();
    let meta_y = 3.0;
    let title_y = meta_y + app.m_small + 2.0;
    let preview_y = title_y + app.m_bold + 2.0;
    let sel_y = app.cat_idx as f32 * row;
    adjust_scroll(&mut app.list_scroll, sel_y, row, h);
    let scroll = app.list_scroll;
    app.texts.begin();
    let len = app.catalog.len();
    // thumbnails shrink in narrow panes so the text keeps a usable width
    let (thumb_w, thumb_h_box) = if w < 520.0 {
        (72.0, 64.0)
    } else {
        (104.0, 96.0)
    };
    let thumb_gap = thumb_w + 12.0;
    for i in 0..len {
        let y = y0 - scroll + i as f32 * row;
        if y + row < y0 || y > y0 + h {
            continue;
        }
        let selected = i == app.cat_idx && app.focus == Focus::List;
        let t = &app.catalog[i];
        let no = t.no;
        let board = t.board.clone();
        let sticky = t.sticky;
        let replies = t.replies;
        let images = t.images;
        let raw_title = t.title();
        let date = t.posts.first().map(|p| p.date.clone()).unwrap_or_default();
        let (thumb_url, preview_full) = match t.posts.first() {
            Some(p) => (
                p.files
                    .first()
                    .map(|f| f.thumb.clone().unwrap_or_else(|| f.src.clone())),
                p.text.lines().collect::<Vec<_>>().join(" "),
            ),
            None => (None, String::new()),
        };
        let title_full: String = format!(
            "{}{}",
            if sticky {
                tr(app.lang, "[закреп] ")
            } else {
                ""
            },
            if raw_title.is_empty() {
                format!("No.{}", no)
            } else {
                raw_title
            }
        );
        let meta_full = format!(
            "No.{} · {} · {} r / {} i{}",
            no,
            board,
            replies,
            images,
            if date.is_empty() {
                String::new()
            } else {
                format!(" · {}", date)
            }
        );
        let show_thumb = thumb_url.is_some() && w >= 320.0;
        let tx = if show_thumb {
            x + 6.0 + thumb_gap + 4.0
        } else {
            x + 12.0
        };
        let avail = (w - (tx - x) - 12.0).max(60.0);
        let title = fit_text(app, engine, &fonts.bold, &title_full, avail - 6.0);
        let meta = fit_text(app, engine, &fonts.small, &meta_full, avail - 4.0);
        // keep the preview to at most two wrapped lines of the small font, measured
        // with the actual font so a wide/tall face cannot spill over the next row
        let max_h = (app.m_small * 2.2) as u32;
        let chars: Vec<char> = preview_full.chars().take(160).collect();
        let full: String = chars.iter().collect();
        let (_, fh) = measure_text(app, engine, &fonts.small, &full, avail as i32);
        let preview: String = if fh <= max_h {
            full
        } else {
            let (mut lo, mut hi) = (0usize, chars.len());
            while lo + 1 < hi {
                let mid = (lo + hi) / 2;
                let mut cand: String = chars.iter().take(mid).collect();
                cand.push('…');
                let (_, hh) = measure_text(app, engine, &fonts.small, &cand, avail as i32);
                if hh <= max_h {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let mut out: String = chars.iter().take(lo).collect();
            out.push('…');
            out
        };
        // thumbnail
        if let (true, Some(url)) = (show_thumb, &thumb_url) {
            let bx = x + 6.0;
            let by = y + ((row - thumb_h_box) * 0.5).max(3.0);
            match app.images.get(url) {
                Some(tex) => {
                    let q = tex.query();
                    let (iw, ih) = (q.width.max(1) as f32, q.height.max(1) as f32);
                    let scale = (thumb_w / iw).min(thumb_h_box / ih);
                    let tw = iw * scale;
                    let th = ih * scale;
                    let dx = bx + (thumb_w - tw) / 2.0;
                    let dy = by + (thumb_h_box - th) / 2.0;
                    let _ = canvas.copy(tex, None, FRect::new(dx, dy, tw, th));
                }
                None => {
                    canvas.set_draw_color(col(mix(theme.bg, theme.sub_alt, 0.55)));
                    let _ = canvas.fill_rect(FRect::new(bx, by, thumb_w, thumb_h_box));
                    app.texts.put(
                        engine,
                        &fonts.small,
                        "…",
                        bx + thumb_w / 2.0 - 4.0,
                        by + thumb_h_box / 2.0 - 9.0,
                        theme.sub,
                        -1,
                    );
                }
            }
        }
        app.texts
            .put(engine, &fonts.small, &meta, tx, y + meta_y, theme.sub, -1);
        app.texts.put(
            engine,
            &fonts.bold,
            &title,
            tx,
            y + title_y,
            if selected { theme.main } else { theme.text },
            -1,
        );
        app.texts.put(
            engine,
            &fonts.small,
            &preview,
            tx,
            y + preview_y,
            if selected { theme.text } else { theme.sub },
            avail as i32,
        );
        if let Some(url) = thumb_url {
            if show_thumb {
                app.request_image(&url);
            }
        }
    }
}

fn draw_thread(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
    width_for_layout: i32,
) {
    let theme = app.theme();
    let th_no = match &app.thread {
        Some(t) => t.no,
        None => {
            app.texts.begin();
            app.texts.put(
                engine,
                &fonts.body,
                "no thread open - Enter on a thread in the list",
                x + 16.0,
                y0 + 16.0,
                theme.sub,
                -1,
            );
            return;
        }
    };
    let need = match &app.tv {
        Some(v) => {
            v.no != th_no || v.width != width_for_layout || v.theme != app.theme_idx || app.tv_dirty
        }
        None => true,
    };
    if need {
        rebuild_thread_view(app, engine, fonts, width_for_layout);
    }
    let tv = match &app.tv {
        Some(v) => v,
        None => return,
    };
    let th = match &app.thread {
        Some(t) => t,
        None => return,
    };
    let view_h = h;
    let sel_y = tv.ys.get(app.post_idx).copied().unwrap_or(0.0);
    let sel_h = tv.hs.get(app.post_idx).copied().unwrap_or(0.0);
    if app.focus == Focus::Thread {
        adjust_scroll(&mut app.thread_scroll, sel_y + 2.0, sel_h - 4.0, view_h);
    }
    let max_scroll = (tv.total - view_h).max(0.0);
    app.thread_scroll = app.thread_scroll.clamp(0.0, max_scroll);
    let scroll = app.thread_scroll;
    app.ref_hits.clear();

    app.texts.begin();
    let mut want_thumbs: Vec<String> = Vec::new();
    for i in 0..tv.slots.len() {
        let py = y0 - scroll + tv.ys[i];
        let ph = tv.hs[i];
        if py + ph < y0 || py > y0 + h {
            continue;
        }
        let selected = i == app.post_idx && app.focus == Focus::Thread;
        if selected {
            canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.85), 255));
            let _ = canvas.fill_rect(FRect::new(x, py + 1.0, w - 2.0, ph - 3.0));
            canvas.set_draw_color(col(theme.main));
            let _ = canvas.fill_rect(FRect::new(x, py + 1.0, 3.0, ph - 3.0));
        }
        let p = &th.posts[i];
        // meta line
        let meta = tv.metas.get(i).map(|s| s.as_str()).unwrap_or("");
        app.texts.put(
            engine,
            &fonts.small,
            meta,
            x + 12.0,
            py + 4.0,
            if selected { theme.main } else { theme.sub },
            -1,
        );
        // body: span-coloured runs, `>>no` references highlighted and clickable
        let head_off = app.post_head_h();
        let body_clip = (x, y0, w, h);
        let line_h = fonts.body.height().max(12) as f32;
        let ref_hits = draw_body(
            &mut app.texts,
            engine,
            &fonts.body,
            canvas,
            &tv.slots[i].layout,
            x + 12.0,
            py + head_off,
            theme,
            line_h,
            body_clip,
        );
        app.ref_hits.extend(ref_hits);
        // thumbnails of every file of the post, wrapped into a grid
        let (cells, _) = thumb_grid(&p.files, (w - 28.0).max(60.0));
        let iy = py + head_off + tv.slots[i].body_h + 6.0;
        for (f, (dx, dy, cw, ch)) in p.files.iter().zip(cells.iter()) {
            let url = f.thumb.clone().unwrap_or_else(|| f.src.clone());
            if !url.is_empty()
                && !app.images.contains_key(&url)
                && !app.pending.contains(&url)
                && !want_thumbs.contains(&url)
            {
                want_thumbs.push(url.clone());
            }
            let rx = x + 12.0 + dx;
            let ry = iy + dy;
            match app.images.get(&url) {
                Some(tex) => {
                    let q = tex.query();
                    let (iw, ih) = (q.width.max(1) as f32, q.height.max(1) as f32);
                    let sc = (cw / iw).min(*ch / ih);
                    let dw = iw * sc;
                    let dh = ih * sc;
                    let ox = rx + (*cw - dw) * 0.5;
                    let oy = ry + (*ch - dh) * 0.5;
                    let _ = canvas.copy(tex, None, FRect::new(ox, oy, dw, dh));
                }
                None => {
                    // placeholder box while the thumbnail downloads
                    canvas.set_blend_mode(BlendMode::Blend);
                    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.75), 200));
                    let _ = canvas.fill_rect(FRect::new(rx, ry, *cw, *ch));
                    canvas.set_blend_mode(BlendMode::None);
                }
            }
        }
    }
    for url in want_thumbs {
        app.request_image(&url);
    }
}

const THEME_ROW_H: f32 = 34.0;

fn draw_settings(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    x: f32,
    y0: f32,
    w: f32,
    h: f32,
) {
    // h is the height of the body area; y0 is its top edge in window coordinates
    let body_top = y0;
    let body_bot = y0 + h;
    let theme = app.theme();
    let fields = settings_fields(app);
    let pad = (w * 0.03).clamp(10.0, 22.0);
    let tx = x + pad;
    let inner_w = (w - pad * 2.0).max(120.0);
    let iw = inner_w as i32;
    let lang = app.lang;
    app.texts.begin();

    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        tr(
            lang,
            "Настройки  (j/k — выбор, Enter — правка/переключить, Esc — закрыть и сохранить)",
        ),
        tx,
        y0 + 10.0,
        theme.main,
        iw,
    );
    let head_bottom = y0 + 10.0 + th as f32 + 8.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(tx, head_bottom, inner_w, 1.0));

    let view_y = head_bottom + 8.0;
    let view_h = (y0 + h - view_y - 8.0).max(40.0);

    // key column width: measured from the widest key, never more than 40% of the pane
    let mut key_w_max = 0u32;
    let mut keys: Vec<String> = Vec::with_capacity(fields.len());
    for (k, _) in &fields {
        let label = format!("{}:", k);
        let (kw, _) = measure_text(app, engine, &fonts.small, &label, -1);
        key_w_max = key_w_max.max(kw);
        keys.push(label);
    }
    let key_col = (key_w_max as f32 + 16.0).min(inner_w * 0.40).max(60.0);
    let val_w = (inner_w - key_col).max(60.0) as i32;

    // pass 1: layout (every row grows with its wrapped value, so long paths never overlap)
    let mut rows: Vec<(f32, f32)> = Vec::with_capacity(fields.len());
    let mut val_texts: Vec<String> = Vec::with_capacity(fields.len());
    let mut cy = 0.0f32;
    for (i, (_, v)) in fields.iter().enumerate() {
        let selected = i == app.set_idx;
        let shown = match &app.editing {
            Some(buf) if selected => format!("{}▏", buf),
            _ => v.clone(),
        };
        let (_, vh) = measure_text(app, engine, &fonts.body, &shown, val_w);
        let row_h = (vh as f32).max(22.0) + 12.0;
        rows.push((cy, row_h));
        cy += row_h;
        val_texts.push(shown);
    }
    let fields_bottom = cy;

    // descriptions are not listed under the fields: each one is a tooltip for its row
    let total_h = fields_bottom;
    // reserve room for the scroll indicator so it never covers the last row
    let (view_h, scrollable) = if total_h > view_h {
        ((view_h - 20.0).max(40.0), true)
    } else {
        (view_h, false)
    };

    // pass 2: scroll (clamped to content, keeps the selected row visible)
    let max_scroll = (total_h - view_h).max(0.0);
    app.settings_scroll = app.settings_scroll.clamp(0.0, max_scroll);
    // follow the selection only when it moved (so manual wheel scrolling sticks)
    if app.settings_sel_last != app.set_idx {
        app.settings_sel_last = app.set_idx;
        if let Some(&(ry, rh)) = rows.get(app.set_idx) {
            let top = ry - app.settings_scroll;
            if top < 0.0 {
                app.settings_scroll = ry;
            } else if top + rh > view_h {
                app.settings_scroll = ry + rh - view_h;
            }
        }
        app.settings_scroll = app.settings_scroll.clamp(0.0, max_scroll);
    }
    let scroll = app.settings_scroll;

    // pass 3: draw inside a clip rect so nothing can spill over the header/footer
    canvas.set_clip_rect(Some(Rect::new(
        x as i32,
        view_y as i32,
        w as u32,
        view_h as u32,
    )));
    app.set_hits.clear();
    for i in 0..fields.len() {
        let (ry, rh) = rows[i];
        let y = view_y + ry - scroll;
        app.set_hits.push((x, y, w, rh, i));
        let selected = i == app.set_idx;
        if selected {
            canvas.set_draw_color(col(theme.sub_alt));
            let _ = canvas.fill_rect(FRect::new(x + 4.0, y, (w - 8.0).max(0.0), rh - 2.0));
            canvas.set_draw_color(col(theme.main));
            let _ = canvas.fill_rect(FRect::new(x + 4.0, y, 3.0, rh - 2.0));
        }
        app.texts.put(
            engine,
            &fonts.small,
            &keys[i],
            tx + 4.0,
            y + 6.0,
            if selected { theme.main } else { theme.sub },
            -1,
        );
        app.texts.put(
            engine,
            &fonts.body,
            &val_texts[i],
            tx + key_col,
            y + 4.0,
            if selected { theme.text } else { theme.sub },
            val_w,
        );
        if selected && app.editing.is_some() {
            canvas.set_draw_color(col_a(theme.main, 180));
            let _ = canvas.fill_rect(FRect::new(tx + key_col - 4.0, y + 2.0, 1.0, rh - 6.0));
        }
    }
    // separator under the fields
    canvas.set_draw_color(col_a(theme.sub, 90));
    let _ = canvas.fill_rect(FRect::new(
        tx,
        (view_y + fields_bottom - scroll + 4.0).max(view_y),
        inner_w,
        1.0,
    ));
    canvas.set_clip_rect(None);
    if scrollable && max_scroll > 0.0 {
        let pct = (scroll / max_scroll * 100.0).round() as i32;
        let ind = tf(
            lang,
            "прокрутка {pct}% · колесо мыши / j/k",
            &[("pct", &pct.to_string())],
        );
        let (iw2, _) = measure_text(app, engine, &fonts.small, &ind, -1);
        app.texts.put(
            engine,
            &fonts.small,
            &ind,
            (x + w - iw2 as f32 - 12.0).max(x + 4.0),
            view_y + view_h + 2.0,
            theme.sub,
            -1,
        );
    }

    // ---- tooltip: what the hovered setting is for ----
    // a row that is scrolled out of the visible area must not react to the pointer
    // the cursor only counts after explicit movement; until then (and after any
    // key press) the tooltip follows the keyboard selection instead
    let hover_row = if app.mouse_active {
        app.mouse.and_then(|(mx, my)| {
            if mx >= x && mx < x + w && my >= view_y && my < view_y + view_h {
                hit(&app.set_hits, mx, my)
            } else {
                None
            }
        })
    } else {
        None
    };
    let content_bottom = view_y + fields_bottom - scroll;
    let avail_h = (body_bot - body_top - 4.0).max(40.0);
    // widest box that still fits into the pane; a taller description gets more
    // width (fewer wrapped lines) until it fits into the body area
    let bw_max = (w - 12.0).max(120.0);
    let tpad = 9.0;
    let measure_tip = |app: &mut App, i: usize| -> (f32, f32, u32, u32) {
        let desc = SETTING_HELP.get(i).map(|(_, d)| tr(lang, d)).unwrap_or("");
        let mut bw = (w * 0.66).clamp(190.0, 460.0).min(bw_max);
        let mut dh = 0u32;
        let mut th = 0u32;
        for _ in 0..4 {
            let text_w = (bw - tpad * 2.0).max(40.0) as i32;
            th = measure_text(app, engine, &fonts.small, &format!("{}:", fields[i].0), -1).1;
            dh = measure_text(app, engine, &fonts.small, desc, text_w).1;
            let box_h = tpad + th as f32 + 3.0 + dh as f32 + tpad;
            if box_h <= avail_h || bw >= bw_max - 0.5 {
                return (bw, box_h, th, dh);
            }
            bw = (bw * 1.4).min(bw_max);
        }
        (bw, tpad + th as f32 + 3.0 + dh as f32 + tpad, th, dh)
    };

    // without a hover the selected row gets the same hint (not while a value is
    // being edited: the field and the keyboard belong to the editor then)
    let kb_target = if app.editing.is_none() && !fields.is_empty() {
        Some(app.set_idx.min(fields.len().saturating_sub(1)))
    } else {
        None
    };
    let target = match hover_row {
        Some(i) => Some(i),
        None => kb_target,
    };
    if let Some(i) = target {
        if SETTING_HELP.get(i).is_some() {
            let key = fields[i].0.clone();
            let (bw, box_h, th, _) = measure_tip(app, i);
            let text_w = (bw - tpad * 2.0).max(40.0) as i32;
            let title = format!("{}:", key);
            let desc = tr(lang, SETTING_HELP[i].1);
            // keep the box inside the body area in window coordinates, flipping it
            // above the pointer when there is no room below
            let max_by = (body_bot - box_h - 4.0).max(body_top + 2.0);
            let (bx, by) = match (hover_row, app.mouse) {
                (Some(_), Some((mx, my))) => {
                    let bx = (mx + 16.0).min(x + w - bw - 6.0).max(x + 6.0);
                    let mut by = my + 22.0;
                    if by + box_h > body_bot - 4.0 {
                        by = my - box_h - 12.0;
                    }
                    (bx, by.max(body_top + 2.0).min(max_by))
                }
                _ => {
                    // keyboard selection: prefer the free space under the list, else
                    // sit right next to the selected row (below it, or above it)
                    let bx = (tx + 4.0).min(x + w - bw - 6.0).max(x + 6.0);
                    let mut by = content_bottom + 8.0;
                    if by + box_h > body_bot - 8.0 {
                        let row = app.set_hits.iter().find(|h| h.4 == i).map(|h| (h.1, h.3));
                        by = match row {
                            Some((ry, rh)) => {
                                let below = ry + rh + 2.0;
                                if below + box_h <= body_bot - 4.0 {
                                    below
                                } else {
                                    ry - box_h - 2.0
                                }
                            }
                            None => content_bottom + 8.0,
                        };
                    }
                    (bx, by.max(body_top + 2.0).min(max_by))
                }
            };
            canvas.set_blend_mode(BlendMode::Blend);
            canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.75), 250));
            let _ = canvas.fill_rect(FRect::new(bx, by, bw, box_h));
            canvas.set_blend_mode(BlendMode::None);
            canvas.set_draw_color(col(theme.main));
            let _ = canvas.fill_rect(FRect::new(bx, by, bw, 1.0));
            let _ = canvas.fill_rect(FRect::new(bx, by + box_h - 1.0, bw, 1.0));
            canvas.set_draw_color(col_a(theme.main, 150));
            let _ = canvas.fill_rect(FRect::new(bx, by, 1.0, box_h));
            let _ = canvas.fill_rect(FRect::new(bx + bw - 1.0, by, 1.0, box_h));
            app.texts.begin();
            app.texts.put(
                engine,
                &fonts.small,
                &title,
                bx + tpad,
                by + tpad,
                theme.main,
                -1,
            );
            app.texts.put(
                engine,
                &fonts.small,
                desc,
                bx + tpad,
                by + tpad + th as f32 + 3.0,
                theme.text,
                text_w,
            );
        }
    }
}

fn draw_theme_picker(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let cur_name = app.cfg.theme.clone();
    let lang = app.lang;
    let theme = app.theme();
    // dim backdrop
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_blend_mode(BlendMode::None);

    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(640.0).max(260.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let ph = (h - m * 2.0).max(160.0);
    let py = ((h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    app.texts.begin();
    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        &tf(
            lang,
            "Тема ({n}): j/k или мышь — предпросмотр, Enter — применить, Esc — отмена",
            &[("n", &theme::THEMES.len().to_string())],
        ),
        cx,
        py + 10.0,
        theme.main,
        inner_w as i32,
    );
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let list_y = head_bottom + 6.0;
    let n = theme::THEMES.len();
    let row_h = THEME_ROW_H;
    let full_h = (py + ph - list_y - pad).max(60.0);
    // list is scrollable -> reserve the bottom line for the scroll indicator
    let list_h = if n as f32 * row_h > full_h {
        (full_h - 20.0).max(40.0)
    } else {
        full_h
    };
    let max_scroll = ((n as f32 * row_h) - list_h).max(0.0);
    app.theme_pick_scroll = app.theme_pick_scroll.clamp(0.0, max_scroll);
    if app.theme_pick_last != app.theme_pick_idx {
        app.theme_pick_last = app.theme_pick_idx;
        let top = app.theme_pick_idx as f32 * row_h - app.theme_pick_scroll;
        if top < 0.0 {
            app.theme_pick_scroll = app.theme_pick_idx as f32 * row_h;
        } else if top + row_h > list_h {
            app.theme_pick_scroll = (app.theme_pick_idx as f32 + 1.0) * row_h - list_h;
        }
        app.theme_pick_scroll = app.theme_pick_scroll.clamp(0.0, max_scroll);
    }
    let scroll = app.theme_pick_scroll;

    let list_x = px + pad * 0.5;
    let list_w = pw - pad;
    app.theme_picker_view = (list_x, list_y, list_w, list_h);
    app.theme_picker_hits.clear();
    canvas.set_clip_rect(Some(Rect::new(
        list_x as i32,
        list_y as i32,
        list_w as u32,
        list_h as u32,
    )));
    for i in 0..n {
        let t = &theme::THEMES[i];
        let ry = list_y - scroll + i as f32 * row_h;
        app.theme_picker_hits
            .push((list_x, ry, list_w, row_h - 2.0, i));
        if ry + row_h < list_y || ry > list_y + list_h {
            continue;
        }
        let hovered = i == app.theme_pick_idx;
        let is_current = t.name.eq_ignore_ascii_case(&cur_name);
        if hovered || is_current {
            canvas.set_draw_color(col(if hovered {
                mix(theme.bg, theme.sub_alt, 0.85)
            } else {
                mix(theme.bg, theme.sub_alt, 0.45)
            }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, list_w, row_h - 2.0));
            canvas.set_draw_color(col(if hovered { theme.main } else { t.main }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, 3.0, row_h - 2.0));
        }
        // the theme's own palette as squares, as tall as the row
        let sq = (row_h - 12.0).max(8.0);
        let sx = list_x + 8.0;
        let sy = ry + (row_h - 2.0 - sq) / 2.0;
        for (j, cc) in [t.bg, t.main, t.sub, t.sub_alt, t.text].iter().enumerate() {
            canvas.set_draw_color(col(*cc));
            let _ = canvas.fill_rect(FRect::new(sx + j as f32 * (sq + 4.0), sy, sq, sq));
        }
        let name_x = sx + 5.0 * (sq + 4.0) + 8.0;
        app.texts.put(
            engine,
            if hovered { &fonts.bold } else { &fonts.body },
            t.name,
            name_x,
            ry + 5.0,
            if hovered { theme.main } else { theme.text },
            -1,
        );
        if is_current {
            let mark = tr(lang, "● текущая");
            let (mw, _) = measure_text(app, engine, &fonts.small, mark, -1);
            app.texts.put(
                engine,
                &fonts.small,
                mark,
                (list_x + list_w - mw as f32 - 8.0).max(name_x),
                ry + 8.0,
                theme.main,
                -1,
            );
        }
    }
    canvas.set_clip_rect(None);
    if max_scroll > 0.0 {
        let pct = (scroll / max_scroll * 100.0).round() as i32;
        let ind = tf(
            lang,
            "{i} из {n} · прокрутка {pct}%",
            &[
                ("i", &(app.theme_pick_idx + 1).to_string()),
                ("n", &n.to_string()),
                ("pct", &pct.to_string()),
            ],
        );
        let (iw2, _) = measure_text(app, engine, &fonts.small, &ind, -1);
        app.texts.put(
            engine,
            &fonts.small,
            &ind,
            (px + pw - iw2 as f32 - 12.0).max(px + 4.0),
            py + ph - 18.0,
            theme.sub,
            -1,
        );
    }
}

fn draw_font_picker<'r>(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    ctx: &'r ttf::Sdl3TtfContext,
    sample_fonts: &mut HashMap<String, ttf::Font<'r>>,
    w: f32,
    h: f32,
) {
    let theme = app.theme();
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_blend_mode(BlendMode::None);

    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(720.0).max(280.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let ph = (h - m * 2.0).max(160.0);
    let py = ((h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    let n = app.fonts_list.len();
    let lang = app.lang;
    app.texts.begin();
    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        &tf(
            lang,
            "Шрифт ({n}): j/k или мышь — предпросмотр, Enter — применить, Esc — отмена",
            &[("n", &n.saturating_sub(1).to_string())],
        ),
        cx,
        py + 10.0,
        theme.main,
        inner_w as i32,
    );
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let list_y = head_bottom + 6.0;
    let row_h = FONT_ROW_H;
    let full_h = (py + ph - list_y - pad).max(60.0);
    let list_h = if n as f32 * row_h > full_h {
        (full_h - 20.0).max(40.0)
    } else {
        full_h
    };
    let max_scroll = ((n as f32 * row_h) - list_h).max(0.0);
    app.font_pick_scroll = app.font_pick_scroll.clamp(0.0, max_scroll);
    if app.font_pick_last != app.font_pick_idx {
        app.font_pick_last = app.font_pick_idx;
        let top = app.font_pick_idx as f32 * row_h - app.font_pick_scroll;
        if top < 0.0 {
            app.font_pick_scroll = app.font_pick_idx as f32 * row_h;
        } else if top + row_h > list_h {
            app.font_pick_scroll = (app.font_pick_idx as f32 + 1.0) * row_h - list_h;
        }
        app.font_pick_scroll = app.font_pick_scroll.clamp(0.0, max_scroll);
    }
    let scroll = app.font_pick_scroll;

    let list_x = px + pad * 0.5;
    let list_w = pw - pad;
    let name_col = (list_w * 0.32).clamp(96.0, 230.0);
    let sample_w = ((list_w - name_col - 14.0).max(60.0)) as i32;
    app.font_picker_hits.clear();
    canvas.set_clip_rect(Some(Rect::new(
        list_x as i32,
        list_y as i32,
        list_w as u32,
        list_h as u32,
    )));
    for i in 0..n {
        let ry = list_y - scroll + i as f32 * row_h;
        app.font_picker_hits
            .push((list_x, ry, list_w, row_h - 2.0, i));
        if ry + row_h < list_y || ry > list_y + list_h {
            continue;
        }
        let (name, path) = app.fonts_list[i].clone();
        let hovered = i == app.font_pick_idx;
        let is_current = path == app.font_pick_orig;
        if hovered || is_current {
            canvas.set_draw_color(col(if hovered {
                mix(theme.bg, theme.sub_alt, 0.85)
            } else {
                mix(theme.bg, theme.sub_alt, 0.45)
            }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, list_w, row_h - 2.0));
            canvas.set_draw_color(col(if hovered { theme.main } else { theme.sub }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, 3.0, row_h - 2.0));
        }
        app.texts.put(
            engine,
            if hovered { &fonts.bold } else { &fonts.small },
            &name,
            list_x + 9.0,
            ry + 11.0,
            if hovered { theme.main } else { theme.text },
            -1,
        );
        // live sample rendered in the font itself; fonts are loaded lazily, only for
        // rows that are actually on screen
        if !path.is_empty() {
            if !sample_fonts.contains_key(&path) {
                if let Ok(f) = ctx.load_font(&path, 16.0) {
                    sample_fonts.insert(path.clone(), f);
                }
            }
            if let Some(sf) = sample_fonts.get(&path) {
                let sample = fit_text(app, engine, sf, font_sample(lang), (sample_w - 6) as f32);
                app.texts.put(
                    engine,
                    sf,
                    &sample,
                    list_x + name_col,
                    ry + 10.0,
                    if hovered { theme.text } else { theme.sub },
                    -1,
                );
            }
        }
    }
    canvas.set_clip_rect(None);
    if max_scroll > 0.0 {
        let pct = (scroll / max_scroll * 100.0).round() as i32;
        let ind = tf(
            lang,
            "{i} из {n} · прокрутка {pct}%",
            &[
                (
                    "i",
                    &(app.font_pick_idx.min(n.saturating_sub(1)) + 1).to_string(),
                ),
                ("n", &n.to_string()),
                ("pct", &pct.to_string()),
            ],
        );
        let (iw2, _) = measure_text(app, engine, &fonts.small, &ind, -1);
        app.texts.put(
            engine,
            &fonts.small,
            &ind,
            (px + pw - iw2 as f32 - 12.0).max(px + 4.0),
            py + ph - 18.0,
            theme.sub,
            -1,
        );
    }
}

fn draw_lang_picker(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let lang = app.lang;
    let theme = app.theme();
    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_blend_mode(BlendMode::None);

    let n = i18n::LANGS.len();
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(560.0).max(260.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let row_h = LANG_ROW_H;
    let ph = (m * 2.0 + 34.0 + n as f32 * row_h + 12.0)
        .min(h - m * 2.0)
        .max(140.0);
    let py = ((h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    app.texts.begin();
    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        tr(
            lang,
            "Выбор языка  (j/k — выбор, Enter — применить, Esc — отмена)",
        ),
        cx,
        py + 10.0,
        theme.main,
        inner_w as i32,
    );
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let list_y = head_bottom + 6.0;
    let list_x = px + pad * 0.5;
    let list_w = pw - pad;
    // the emoji font ships only one (very large) bitmap strike, so render each
    // flag to a texture once and blit it scaled down into the row
    if app.flags.len() != n {
        app.flags = (0..n).map(|_| None).collect();
    }
    if let Some(ef) = &fonts.emoji {
        let tc = canvas.texture_creator();
        for i in 0..n {
            if app.flags[i].is_some() {
                continue;
            }
            if let Ok(surf) = ef.render(i18n::LANGS[i].flag()).blended(Color::WHITE) {
                if let Ok(tex) = tc.create_texture_from_surface(&surf) {
                    app.flags[i] = Some(tex);
                }
            }
        }
    }
    app.lang_picker_hits.clear();
    canvas.set_clip_rect(Some(Rect::new(
        list_x as i32,
        list_y as i32,
        list_w as u32,
        (py + ph - list_y - pad).max(40.0) as u32,
    )));
    for i in 0..n {
        let l = i18n::LANGS[i];
        let ry = list_y + i as f32 * row_h;
        app.lang_picker_hits
            .push((list_x, ry, list_w, row_h - 2.0, i));
        let hovered = i == app.lang_pick_idx;
        let is_current = l == app.lang_pick_orig;
        if hovered || is_current {
            canvas.set_draw_color(col(if hovered {
                mix(theme.bg, theme.sub_alt, 0.85)
            } else {
                mix(theme.bg, theme.sub_alt, 0.45)
            }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, list_w, row_h - 2.0));
            canvas.set_draw_color(col(if hovered { theme.main } else { theme.sub }));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, 3.0, row_h - 2.0));
        }
        let mut tx = list_x + 10.0;
        if let Some(tex) = app.flags[i].as_ref() {
            let fh = (row_h * 0.55).clamp(12.0, 22.0);
            let fw = fh * 1.3;
            let fy = ry + (row_h - 2.0 - fh) * 0.5;
            let _ = canvas.copy(tex, None, FRect::new(tx, fy, fw, fh));
            tx += fw + 8.0;
        }
        let (nw, _) = app.texts.put(
            engine,
            if hovered { &fonts.bold } else { &fonts.body },
            l.native(),
            tx,
            ry + 5.0,
            if hovered { theme.main } else { theme.text },
            -1,
        );
        // English name and a sample of the language right after the native one
        let en = l.english();
        let (ew, _) = app.texts.put(
            engine,
            &fonts.small,
            en,
            tx + nw as f32 + 12.0,
            ry + 9.0,
            theme.sub,
            -1,
        );
        let sample_x = tx + nw as f32 + ew as f32 + 24.0;
        let sample_w = (list_x + list_w - sample_x - 8.0).max(0.0) as i32;
        if sample_w > 24 {
            let sample = fit_text(
                app,
                engine,
                &fonts.small,
                tr(l, "выберите сайт"),
                sample_w as f32,
            );
            app.texts.put(
                engine,
                &fonts.small,
                &sample,
                sample_x,
                ry + 9.0,
                theme.sub,
                -1,
            );
        }
        if is_current {
            let mark = tr(lang, "● текущая");
            let (mw, _) = measure_text(app, engine, &fonts.small, mark, -1);
            app.texts.put(
                engine,
                &fonts.small,
                mark,
                (list_x + list_w - mw as f32 - 8.0).max(list_x + 8.0),
                ry + 9.0,
                theme.main,
                -1,
            );
        }
    }
    canvas.set_clip_rect(None);
}

const ATT_ROW_H: f32 = 86.0;

fn draw_attach_modal(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let lang = app.lang;
    let theme = app.theme();
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(700.0).max(260.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    let row_h = ATT_ROW_H;
    let (n, idx) = match &app.attach {
        Some(a) => (a.items.len(), a.idx),
        None => return,
    };
    let rows_total = n as f32 * row_h;
    let avail_list = (h - m * 2.0 - 46.0 - pad).max(row_h);
    let list_h = rows_total.min(avail_list);
    let scrollable = rows_total > list_h + 0.5;
    let extra = if scrollable { 18.0 } else { 0.0 };
    let ph = (46.0 + list_h + pad + extra).min(h - m * 2.0).max(160.0);
    let py = ((h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    app.texts.begin();
    let (_, th) = app.texts.put(
        engine,
        &fonts.bold,
        tr(
            lang,
            "Вложения и ответы поста  (j/k — выбор, Enter — открыть, Esc — назад)",
        ),
        cx,
        py + 10.0,
        theme.main,
        inner_w as i32,
    );
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let list_y = head_bottom + 6.0;
    let list_x = px + pad * 0.5;
    let list_w = (pw - pad).max(80.0);
    let view_h = (py + ph - list_y - pad - extra).max(row_h);

    // keep the selected row visible only when the selection moved (wheel scrolling
    // must not be snapped back every frame)
    let mut scroll = 0.0f32;
    if let Some(a) = app.attach.as_mut() {
        if a.last != a.idx {
            let sel_y = a.idx as f32 * row_h;
            if sel_y < a.scroll {
                a.scroll = sel_y;
            }
            if sel_y + row_h > a.scroll + view_h {
                a.scroll = sel_y + row_h - view_h;
            }
            a.last = a.idx;
        }
        let max_scroll = (rows_total - view_h).max(0.0);
        a.scroll = a.scroll.clamp(0.0, max_scroll);
        scroll = a.scroll;
        a.hits.clear();
    }

    let items: Vec<AttachItem> = match &app.attach {
        Some(a) => a
            .items
            .iter()
            .map(|it| AttachItem {
                target: it.target.clone(),
                thumb: it.thumb.clone(),
                name: it.name.clone(),
                meta: it.meta.clone(),
            })
            .collect(),
        None => return,
    };
    let mut hits = Vec::new();

    canvas.set_clip_rect(Some(Rect::new(
        list_x as i32,
        list_y as i32,
        list_w as u32,
        view_h as u32,
    )));
    let thumb_w = 96.0f32;
    let thumb_h = 68.0f32;
    for (i, it) in items.iter().enumerate() {
        let ry = list_y + i as f32 * row_h - scroll;
        if ry + row_h < list_y || ry > list_y + view_h {
            continue;
        }
        hits.push((list_x, ry, list_w, row_h - 2.0, i));
        let selected = i == idx;
        if selected {
            canvas.set_draw_color(col(mix(theme.bg, theme.sub_alt, 0.85)));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, list_w, row_h - 2.0));
            canvas.set_draw_color(col(theme.main));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, 3.0, row_h - 2.0));
        }
        let bx = list_x + 10.0;
        let by = ry + (row_h - 2.0 - thumb_h) * 0.5;
        if matches!(it.target, AttachTarget::Post { .. }) {
            // quoted post: a `>>` badge instead of a thumbnail
            canvas.set_blend_mode(BlendMode::Blend);
            canvas.set_draw_color(col_a(mix(theme.bg, theme.main, 0.18), 255));
            let _ = canvas.fill_rect(FRect::new(bx, by, thumb_w, thumb_h));
            canvas.set_blend_mode(BlendMode::None);
            canvas.set_draw_color(col_a(theme.main, 200));
            let _ = canvas.fill_rect(FRect::new(bx, by + thumb_h - 2.0, thumb_w, 1.0));
            let (tw, th) = measure_text(app, engine, &fonts.bold, ">>", -1);
            app.texts.put(
                engine,
                &fonts.bold,
                ">>",
                bx + (thumb_w - tw as f32) * 0.5,
                by + (thumb_h - th as f32) * 0.5,
                theme.main,
                -1,
            );
        } else {
            match app.images.get(&it.thumb) {
                Some(tex) => {
                    let q = tex.query();
                    let (iw, ih) = (q.width.max(1) as f32, q.height.max(1) as f32);
                    let sc = (thumb_w / iw).min(thumb_h / ih);
                    let dw = iw * sc;
                    let dh = ih * sc;
                    let ox = bx + (thumb_w - dw) * 0.5;
                    let oy = by + (thumb_h - dh) * 0.5;
                    let _ = canvas.copy(tex, None, FRect::new(ox, oy, dw, dh));
                }
                None => {
                    canvas.set_blend_mode(BlendMode::Blend);
                    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.7), 210));
                    let _ = canvas.fill_rect(FRect::new(bx, by, thumb_w, thumb_h));
                    canvas.set_blend_mode(BlendMode::None);
                }
            }
        }
        let tx = bx + thumb_w + 12.0;
        let text_w = (list_x + list_w - tx - 8.0).max(40.0);
        let name = fit_text_local(engine, &fonts.bold, &it.name, text_w);
        app.texts.put(
            engine,
            &fonts.bold,
            &name,
            tx,
            ry + 12.0,
            if selected { theme.main } else { theme.text },
            -1,
        );
        let meta = if it.meta.is_empty() {
            format!("#{}", i + 1)
        } else {
            format!("#{} · {}", i + 1, it.meta)
        };
        let meta = fit_text_local(engine, &fonts.small, &meta, text_w);
        app.texts.put(
            engine,
            &fonts.small,
            &meta,
            tx,
            ry + 16.0 + app.m_bold,
            theme.sub,
            -1,
        );
    }
    canvas.set_clip_rect(None);
    if let Some(a) = app.attach.as_mut() {
        a.hits = hits;
    }
    if scrollable {
        let max_scroll = (rows_total - view_h).max(1.0);
        let pct = ((scroll / max_scroll) * 100.0).round().clamp(0.0, 100.0) as i32;
        let txt = tf(
            lang,
            "{i} из {n} · прокрутка {pct}%",
            &[
                ("i", &(idx + 1).to_string()),
                ("n", &n.to_string()),
                ("pct", &pct.to_string()),
            ],
        );
        let (tw, _) = measure_text(app, engine, &fonts.small, &txt, -1);
        let sx = (list_x + list_w - tw as f32 - 4.0).max(list_x);
        app.texts.put(
            engine,
            &fonts.small,
            &txt,
            sx,
            py + ph - pad - 14.0,
            theme.sub,
            -1,
        );
    }
}

/// Draw the post modal: meta, wrapped body with highlighted `>>no` refs,
/// file thumbnails, then the post's files and quoted posts as a selectable list.
fn draw_post_modal(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let lang = app.lang;
    let theme = app.theme();
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(760.0).max(280.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let py = (h * 0.03).clamp(8.0, 32.0);
    let ph = (h - py * 2.0).max(180.0);
    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    // the post on show; when the thread no longer has it, close the modal
    let cur_no = match app.post_modal.as_ref() {
        Some(mm) => mm.cur(),
        None => return,
    };
    let post = match app
        .thread
        .as_ref()
        .and_then(|t| t.posts.iter().find(|p| p.no == cur_no))
        .cloned()
    {
        Some(p) => p,
        None => {
            app.post_modal = None;
            return;
        }
    };
    let entries = post_entries(app, &post);

    app.texts.begin();
    let title = fit_text_local(engine, &fonts.bold, &post_meta(&post), inner_w);
    let (_, th) = app
        .texts
        .put(engine, &fonts.bold, &title, cx, py + 10.0, theme.main, -1);
    let sep_y = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, sep_y, inner_w, 1.0));

    let row_h = (app.m_body + 8.0).max(24.0);
    let foot_y = py + ph - pad - app.m_small;
    let n = entries.len();
    let list_h = if n == 0 {
        0.0
    } else {
        (n as f32 * row_h).min((ph * 0.34).max(row_h * 2.0))
    };
    let list_bottom = foot_y - 4.0;
    let list_top = list_bottom - list_h;
    let body_top = sep_y + 6.0;
    let body_bottom = if n > 0 { list_top - 6.0 } else { foot_y - 4.0 };
    let body_view_h = (body_bottom - body_top).max(40.0);

    // body layout, cached per (post, width, theme)
    let wrap_w = (inner_w - 4.0).max(80.0);
    let line_h = fonts.body.height().max(12) as f32;
    let theme_idx = app.theme_idx;
    let need_layout = match app.post_modal.as_ref().and_then(|mm| mm.layout.as_ref()) {
        Some((lno, lw, lt, _)) => {
            *lno != cur_no || *lt != theme_idx || (*lw as f32 - wrap_w).abs() > 0.5
        }
        None => true,
    };
    if need_layout {
        let layout =
            build_body_layout(engine, &fonts.body, &post.text, &post.spans, wrap_w, line_h);
        if let Some(mm) = app.post_modal.as_mut() {
            mm.layout = Some((cur_no, wrap_w as i32, theme_idx, layout));
        }
    }
    let (cells, grid_h) = thumb_grid(&post.files, inner_w);
    let content_h = {
        let lh = app
            .post_modal
            .as_ref()
            .and_then(|mm| mm.layout.as_ref())
            .map(|(_, _, _, l)| l.h)
            .unwrap_or(0.0);
        lh + if grid_h > 0.0 { grid_h + 10.0 } else { 0.0 }
    };
    let max_scroll = (content_h - body_view_h).max(0.0);
    let scroll = {
        let mm = app.post_modal.as_mut().unwrap();
        mm.scroll = mm.scroll.clamp(0.0, max_scroll);
        mm.max_scroll = max_scroll;
        mm.view_h = body_view_h;
        mm.scroll
    };

    // body: text runs with `>>no` boxes, then the post's thumbnails
    canvas.set_clip_rect(Some(Rect::new(
        cx as i32,
        body_top as i32,
        inner_w as u32,
        body_view_h as u32,
    )));
    let mut ref_hits: Vec<(f32, f32, f32, f32, u64)> = Vec::new();
    {
        let layout_ref = app
            .post_modal
            .as_ref()
            .and_then(|mm| mm.layout.as_ref())
            .map(|(_, _, _, l)| l);
        if let Some(layout) = layout_ref {
            ref_hits = draw_body(
                &mut app.texts,
                engine,
                &fonts.body,
                canvas,
                layout,
                cx,
                body_top - scroll,
                theme,
                line_h,
                (cx, body_top, inner_w, body_view_h),
            );
        }
    }
    let thumbs_y = body_top - scroll + content_h - if grid_h > 0.0 { grid_h } else { 0.0 };
    for (f, (dx, dy, cw, ch)) in post.files.iter().zip(cells.iter()) {
        let ry = thumbs_y + dy;
        if ry + *ch < body_top || ry > body_top + body_view_h {
            continue;
        }
        let url = f.thumb.clone().unwrap_or_else(|| f.src.clone());
        let rx = cx + dx;
        match app.images.get(&url) {
            Some(tex) => {
                let q = tex.query();
                let (iw, ih) = (q.width.max(1) as f32, q.height.max(1) as f32);
                let sc = (cw / iw).min(*ch / ih);
                let dw = iw * sc;
                let dh = ih * sc;
                let ox = rx + (*cw - dw) * 0.5;
                let oy = ry + (*ch - dh) * 0.5;
                let _ = canvas.copy(tex, None, FRect::new(ox, oy, dw, dh));
            }
            None => {
                canvas.set_blend_mode(BlendMode::Blend);
                canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.75), 200));
                let _ = canvas.fill_rect(FRect::new(rx, ry, *cw, *ch));
                canvas.set_blend_mode(BlendMode::None);
            }
        }
    }
    canvas.set_clip_rect(None);

    // entry list: files first, then `>>no` quoted posts
    let mut hits: Vec<(f32, f32, f32, f32, usize)> = Vec::new();
    if n > 0 {
        canvas.set_draw_color(col_a(theme.sub, 110));
        let _ = canvas.fill_rect(FRect::new(cx, list_top - 4.0, inner_w, 1.0));
        let list_scroll = {
            let mm = app.post_modal.as_mut().unwrap();
            let rows_total = n as f32 * row_h;
            if mm.last != mm.idx {
                let sel_y = mm.idx as f32 * row_h;
                if sel_y < mm.list_scroll {
                    mm.list_scroll = sel_y;
                }
                if sel_y + row_h > mm.list_scroll + list_h {
                    mm.list_scroll = sel_y + row_h - list_h;
                }
                mm.last = mm.idx;
            }
            mm.list_scroll = mm.list_scroll.clamp(0.0, (rows_total - list_h).max(0.0));
            mm.list_scroll
        };
        let sel_idx = app.post_modal.as_ref().map(|mm| mm.idx).unwrap_or(0);
        canvas.set_clip_rect(Some(Rect::new(
            cx as i32,
            list_top as i32,
            inner_w as u32,
            list_h as u32,
        )));
        for (i, it) in entries.iter().enumerate() {
            let ry = list_top + i as f32 * row_h - list_scroll;
            if ry + row_h < list_top || ry > list_top + list_h {
                continue;
            }
            hits.push((cx, ry, inner_w, row_h - 2.0, i));
            let selected = i == sel_idx;
            if selected {
                canvas.set_draw_color(col(mix(theme.bg, theme.sub_alt, 0.85)));
                let _ = canvas.fill_rect(FRect::new(cx, ry, inner_w, row_h - 2.0));
                canvas.set_draw_color(col(theme.main));
                let _ = canvas.fill_rect(FRect::new(cx, ry, 3.0, row_h - 2.0));
            }
            let is_post = matches!(it.target, AttachTarget::Post { .. });
            let name = fit_text_local(engine, &fonts.bold, &it.name, inner_w * 0.55);
            let (nw, _) = measure_text(app, engine, &fonts.bold, &name, -1);
            app.texts.put(
                engine,
                &fonts.bold,
                &name,
                cx + 10.0,
                ry + 1.0,
                if is_post {
                    theme.main
                } else if selected {
                    theme.main
                } else {
                    theme.text
                },
                -1,
            );
            if !it.meta.is_empty() {
                let mx = cx + 10.0 + nw as f32 + 10.0;
                let mw = (cx + inner_w - mx - 6.0).max(30.0);
                let meta = fit_text_local(engine, &fonts.small, &it.meta, mw);
                app.texts.put(
                    engine,
                    &fonts.small,
                    &meta,
                    mx,
                    ry + (row_h - 2.0 - app.m_small) * 0.5,
                    theme.sub,
                    -1,
                );
            }
        }
        canvas.set_clip_rect(None);
    }
    if let Some(mm) = app.post_modal.as_mut() {
        mm.hits = hits;
        mm.ref_hits = ref_hits;
    }

    // footer: the current status message (e.g. the copied link) or the key hint
    let foot_txt = if app.status.is_empty() {
        tr(
            lang,
            "y — ссылка на пост · Enter — открыть · Esc — назад · PgDn/PgUp — прокрутка",
        )
        .to_string()
    } else {
        app.status.clone()
    };
    let foot_txt = fit_text_local(engine, &fonts.small, &foot_txt, inner_w);
    app.texts.put(
        engine,
        &fonts.small,
        &foot_txt,
        cx,
        foot_y,
        if app.status.is_empty() {
            theme.sub
        } else {
            theme.main
        },
        -1,
    );
}

/// `~/…` instead of the home prefix, for the modal title.
fn short_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() && (s == home || s.starts_with(&format!("{}/", home))) {
        format!("~{}", &s[home.len()..])
    } else {
        s
    }
}

/// Shorten a path from the left (the tail is what matters) until it fits `max_w`.
fn fit_path_left(engine: &ttf::TextEngine, font: &ttf::Font, s: &str, max_w: f32) -> String {
    let tw = |t: &str| {
        engine
            .create_text(font, t)
            .ok()
            .map(|x| x.size().0 as f32)
            .unwrap_or(0.0)
    };
    if tw(s) <= max_w {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    for start in 1..chars.len() {
        let cand: String = std::iter::once('…')
            .chain(chars[start..].iter().cloned())
            .collect();
        if tw(&cand) <= max_w {
            return cand;
        }
    }
    "…".into()
}

fn draw_compose_modal(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let lang = app.lang;
    let theme = app.theme();
    let (
        board,
        thread,
        path_disp,
        text,
        files,
        error,
        captcha,
        captcha_error,
        posting,
        captcha_line,
        needs_captcha,
    ) = match &app.compose_modal {
        Some(m) => (
            m.board.clone(),
            m.thread,
            short_path(&m.path),
            m.parsed.text.clone(),
            m.parsed
                .files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>(),
            m.error.clone(),
            m.captcha.as_ref().map(|c| (c.req, c.keyboard_b64.len())),
            m.captcha_error.clone(),
            m.posting,
            m.parsed
                .captcha
                .as_ref()
                .map(|t| t.join(" "))
                .unwrap_or_default(),
            m.needs_captcha,
        ),
        None => return,
    };
    let editor = editor_display(&app.cfg.editor_cmd);
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(760.0).max(280.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    let ph = (h * 0.86).clamp(240.0, (h - 20.0).max(240.0));
    let py = ((h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h));
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    app.texts.begin();
    let title = if thread == 0 {
        tf(lang, "Новый пост в /{board}/", &[("board", &board)])
    } else {
        tf(
            lang,
            "Ответ в /{board}/ · тред {thread}",
            &[("board", &board), ("thread", &thread.to_string())],
        )
    };
    let title = fit_text_local(engine, &fonts.bold, &title, inner_w);
    let (_, th) = app
        .texts
        .put(engine, &fonts.bold, &title, cx, py + 10.0, theme.main, -1);
    let mut y = py + 10.0 + th as f32 + 5.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, y, inner_w, 1.0));
    y += 8.0;
    let info1 = tf(lang, "файл: {path}", &[("path", &path_disp)]);
    let (_, h1) = app.texts.put(
        engine,
        &fonts.small,
        &info1,
        cx,
        y,
        theme.sub,
        inner_w as i32,
    );
    y += h1 as f32 + 2.0;
    let info2 = tf(lang, "редактор: {editor}", &[("editor", &editor)]);
    let (_, h2) = app.texts.put(
        engine,
        &fonts.small,
        &info2,
        cx,
        y,
        theme.sub,
        inner_w as i32,
    );
    y += h2 as f32 + 2.0;
    if !files.is_empty() {
        let fi = tf(lang, "вложения: {n}", &[("n", &files.len().to_string())]);
        let (_, hf) = app
            .texts
            .put(engine, &fonts.small, &fi, cx, y, theme.main, inner_w as i32);
        y += hf as f32;
        for f in files.iter().take(2) {
            let fl = fit_path_left(engine, &fonts.small, f, inner_w);
            let (_, hfl) = app
                .texts
                .put(engine, &fonts.small, &fl, cx + 12.0, y, theme.sub, -1);
            y += hfl as f32;
        }
        if files.len() > 2 {
            let more = tf(lang, "… ещё {n}", &[("n", &(files.len() - 2).to_string())]);
            let (_, hm) = app
                .texts
                .put(engine, &fonts.small, &more, cx + 12.0, y, theme.sub, -1);
            y += hm as f32;
        }
        y += 3.0;
    }
    if posting {
        let (_, hp) = app.texts.put(
            engine,
            &fonts.small,
            tr(lang, "отправляю пост…"),
            cx,
            y,
            theme.main,
            inner_w as i32,
        );
        y += hp as f32 + 2.0;
    }
    if !error.is_empty() {
        let (_, he) = app.texts.put(
            engine,
            &fonts.small,
            &error,
            cx,
            y,
            theme.main,
            inner_w as i32,
        );
        y += he as f32 + 3.0;
    }
    // ---- captcha ----
    if needs_captcha {
        if let Some((req, kb_len)) = captcha {
            let head = tr(lang, "капча (впишите номера в :captcha)");
            let (_, hh) = app.texts.put(
                engine,
                &fonts.small,
                &head,
                cx,
                y,
                theme.main,
                inner_w as i32,
            );
            y += hh as f32 + 2.0;
            if !captcha_error.is_empty() {
                let line = tf(lang, "капча: {error}", &[("error", &captcha_error)]);
                let (_, hce) = app.texts.put(
                    engine,
                    &fonts.small,
                    &line,
                    cx,
                    y,
                    theme.main,
                    inner_w as i32,
                );
                y += hce as f32 + 2.0;
            }
            // challenge picture (300x100), scaled to fit
            let img_key = captcha_img_key(req);
            let ch = if let Some(tex) = app.images.get(&img_key) {
                let q = tex.query();
                let iw = q.width.max(1) as f32;
                let ih = q.height.max(1) as f32;
                let max_w = inner_w.min(540.0);
                let max_h = (inner_w / 3.0).min(120.0);
                let sc = (max_w / iw).min(max_h / ih);
                let cw = iw * sc;
                let ch = ih * sc;
                let ix = cx + (inner_w - cw) * 0.5;
                let _ = canvas.copy(tex, None, FRect::new(ix, y, cw, ch));
                ch
            } else {
                let cw = inner_w.min(420.0);
                let ch = 42.0;
                canvas.set_blend_mode(BlendMode::Blend);
                canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.7), 210));
                let _ = canvas.fill_rect(FRect::new(cx, y, cw, ch));
                canvas.set_blend_mode(BlendMode::None);
                app.texts.put(
                    engine,
                    &fonts.small,
                    tr(lang, "капча загружается…"),
                    cx + 6.0,
                    y + 12.0,
                    theme.sub,
                    -1,
                );
                ch
            };
            y += ch + 5.0;
            // 8 numbered icons in one row
            if kb_len > 0 {
                let gap = 4.0f32;
                let cell_w =
                    ((inner_w - gap * (kb_len as f32 - 1.0)) / kb_len as f32).clamp(18.0, 72.0);
                let icon_h = cell_w * 43.0 / 50.0;
                let row_w = cell_w * kb_len as f32 + gap * (kb_len as f32 - 1.0);
                let start_x = cx + (inner_w - row_w) * 0.5;
                for i in 0..kb_len {
                    let ix = start_x + i as f32 * (cell_w + gap);
                    let key = captcha_kb_key(req, i);
                    if let Some(tex) = app.images.get(&key) {
                        let q = tex.query();
                        let iw = q.width.max(1) as f32;
                        let ih = q.height.max(1) as f32;
                        let sc = (cell_w / iw).min(icon_h / ih);
                        let dw = iw * sc;
                        let dh = ih * sc;
                        let _ = canvas.copy(
                            tex,
                            None,
                            FRect::new(ix + (cell_w - dw) * 0.5, y + (icon_h - dh) * 0.5, dw, dh),
                        );
                    } else {
                        canvas.set_blend_mode(BlendMode::Blend);
                        canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.7), 210));
                        let _ = canvas.fill_rect(FRect::new(ix, y, cell_w, icon_h));
                        canvas.set_blend_mode(BlendMode::None);
                    }
                    let label = (i + 1).to_string();
                    let (tw, th) = measure_text(app, engine, &fonts.small, &label, -1);
                    app.texts.put(
                        engine,
                        &fonts.small,
                        &label,
                        ix + (cell_w - tw as f32) * 0.5,
                        y + icon_h + 1.0,
                        theme.text,
                        -1,
                    );
                    let _ = th;
                }
                y += icon_h + app.m_small + 4.0;
            }
            if !captcha_line.is_empty() {
                let line = tf(lang, "капча в файле: {line}", &[("line", &captcha_line)]);
                let line = fit_text_local(engine, &fonts.small, &line, inner_w);
                let (_, hc) = app
                    .texts
                    .put(engine, &fonts.small, &line, cx, y, theme.sub, -1);
                y += hc as f32 + 2.0;
            }
            y += 4.0;
        } else if captcha_error.is_empty() {
            let (_, hl) = app.texts.put(
                engine,
                &fonts.small,
                tr(lang, "капча загружается…"),
                cx,
                y,
                theme.sub,
                inner_w as i32,
            );
            y += hl as f32 + 4.0;
        } else {
            let line = tf(lang, "капча: {error}", &[("error", &captcha_error)]);
            let (_, he) = app.texts.put(
                engine,
                &fonts.small,
                &line,
                cx,
                y,
                theme.main,
                inner_w as i32,
            );
            y += he as f32 + 4.0;
        }
    }
    let hint = tr(
        lang,
        ":send — отправить · :cancel — отменить · Esc — отмена",
    );
    let hint = fit_text_local(engine, &fonts.small, hint, inner_w);
    let hint_y = py + ph - pad - app.m_small;
    let preview_y = y;
    let preview_h = (hint_y - 8.0 - preview_y).max(8.0);
    canvas.set_clip_rect(Some(Rect::new(
        cx as i32,
        preview_y as i32,
        inner_w as u32,
        preview_h as u32,
    )));
    if text.trim().is_empty() {
        app.texts.put(
            engine,
            &fonts.body,
            tr(lang, "текст пуст"),
            cx,
            preview_y,
            theme.sub,
            inner_w as i32,
        );
    } else {
        app.texts.put(
            engine,
            &fonts.body,
            &text,
            cx,
            preview_y,
            theme.text,
            inner_w as i32,
        );
    }
    canvas.set_clip_rect(None);
    app.texts
        .put(engine, &fonts.small, &hint, cx, hint_y, theme.sub, -1);
}

fn draw_save_modal(
    app: &mut App,
    engine: &ttf::TextEngine,
    fonts: &Fonts,
    canvas: &mut WindowCanvas,
    w: f32,
    h: f32,
) {
    let lang = app.lang;
    let theme = app.theme();
    let foot_h = app.foot_h();
    let m = (w * 0.04).clamp(8.0, 48.0);
    let pw = (w - m * 2.0).min(760.0).max(280.0);
    let px = ((w - pw) / 2.0).max(0.0);
    let pad = (pw * 0.03).clamp(10.0, 18.0);
    let cx = px + pad;
    let inner_w = (pw - pad * 2.0).max(120.0);
    let row_h = app.save_row_h();
    let (n, idx) = match &app.save_modal {
        Some(s) => (s.rows.len(), s.idx),
        None => return,
    };
    let rows_total = n as f32 * row_h;
    let avail_list = (h - foot_h - m * 2.0 - 46.0 - pad).max(row_h);
    let list_h = rows_total.min(avail_list);
    let scrollable = rows_total > list_h + 0.5;
    let extra = if scrollable { 18.0 } else { 0.0 };
    let ph = (46.0 + list_h + pad + extra)
        .min((h - foot_h - m * 2.0).max(140.0))
        .max(140.0);
    let py = ((h - foot_h - ph) / 2.0).max(0.0);

    canvas.set_blend_mode(BlendMode::Blend);
    canvas.set_draw_color(col_a(mix(theme.bg, 0x000000, 0.4), 195));
    let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, h - foot_h));
    canvas.set_draw_color(col_a(mix(theme.bg, theme.sub_alt, 0.6), 248));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, ph));
    canvas.set_blend_mode(BlendMode::None);
    canvas.set_draw_color(col_a(theme.main, 255));
    let _ = canvas.fill_rect(FRect::new(px, py, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py + ph - 1.0, pw, 1.0));
    let _ = canvas.fill_rect(FRect::new(px, py, 1.0, ph));
    let _ = canvas.fill_rect(FRect::new(px + pw - 1.0, py, 1.0, ph));

    app.texts.begin();
    let dir_disp = match &app.save_modal {
        Some(s) => short_path(&s.dir),
        None => return,
    };
    let title = tf(lang, "Куда сохранить: {path}", &[("path", &dir_disp)]);
    let title = fit_path_left(engine, &fonts.bold, &title, inner_w);
    let (_, th) = app
        .texts
        .put(engine, &fonts.bold, &title, cx, py + 10.0, theme.main, -1);
    let head_bottom = py + 10.0 + th as f32 + 6.0;
    canvas.set_draw_color(col_a(theme.sub, 110));
    let _ = canvas.fill_rect(FRect::new(cx, head_bottom, inner_w, 1.0));

    let list_y = head_bottom + 6.0;
    let list_x = px + pad * 0.5;
    let list_w = (pw - pad).max(80.0);
    let view_h = (py + ph - list_y - pad - extra).max(row_h);

    // keep the selected row visible only when the selection moved (wheel scrolling
    // must not be snapped back every frame)
    let mut scroll = 0.0f32;
    if let Some(s) = app.save_modal.as_mut() {
        if s.last != s.idx {
            let sel_y = s.idx as f32 * row_h;
            if sel_y < s.scroll {
                s.scroll = sel_y;
            }
            if sel_y + row_h > s.scroll + view_h {
                s.scroll = sel_y + row_h - view_h;
            }
            s.last = s.idx;
        }
        let max_scroll = (rows_total - view_h).max(0.0);
        s.scroll = s.scroll.clamp(0.0, max_scroll);
        scroll = s.scroll;
        s.hits.clear();
    }

    let rows: Vec<(String, bool)> = match &app.save_modal {
        Some(s) => s
            .rows
            .iter()
            .map(|r| match r {
                SaveRow::Here => (tr(lang, "· эта папка (сохранить сюда)").to_string(), false),
                SaveRow::Up => (tr(lang, "..  наверх").to_string(), false),
                SaveRow::Sub(nm) => (format!("{}/", nm), true),
            })
            .collect(),
        None => return,
    };
    let mut hits = Vec::new();
    canvas.set_clip_rect(Some(Rect::new(
        list_x as i32,
        list_y as i32,
        list_w as u32,
        view_h as u32,
    )));
    for (i, (label, is_sub)) in rows.iter().enumerate() {
        let ry = list_y + i as f32 * row_h - scroll;
        if ry + row_h < list_y || ry > list_y + view_h {
            continue;
        }
        hits.push((list_x, ry, list_w, row_h - 2.0, i));
        let selected = i == idx;
        if selected {
            canvas.set_draw_color(col(mix(theme.bg, theme.sub_alt, 0.85)));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, list_w, row_h - 2.0));
            canvas.set_draw_color(col(theme.main));
            let _ = canvas.fill_rect(FRect::new(list_x, ry, 3.0, row_h - 2.0));
        }
        let text_w = (list_w - 24.0).max(40.0);
        let label = fit_text_local(engine, &fonts.body, label, text_w);
        let color = if selected {
            theme.main
        } else if *is_sub {
            theme.text
        } else {
            theme.sub
        };
        app.texts.put(
            engine,
            &fonts.body,
            &label,
            list_x + 12.0,
            ry + ((row_h - 2.0 - app.m_body) * 0.5).max(1.0),
            color,
            -1,
        );
    }
    canvas.set_clip_rect(None);
    if let Some(s) = app.save_modal.as_mut() {
        s.hits = hits;
    }
    if scrollable {
        let max_scroll = (rows_total - view_h).max(1.0);
        let pct = ((scroll / max_scroll) * 100.0).round().clamp(0.0, 100.0) as i32;
        let txt = tf(
            lang,
            "{i} из {n} · прокрутка {pct}%",
            &[
                ("i", &(idx + 1).to_string()),
                ("n", &n.to_string()),
                ("pct", &pct.to_string()),
            ],
        );
        let (tw, _) = measure_text(app, engine, &fonts.small, &txt, -1);
        let sx = (list_x + list_w - tw as f32 - 4.0).max(list_x);
        app.texts.put(
            engine,
            &fonts.small,
            &txt,
            sx,
            py + ph - pad - 14.0,
            theme.sub,
            -1,
        );
    }

    // footer with the key hint (the viewer hides the real footer)
    canvas.set_draw_color(col(theme.sub_alt));
    let _ = canvas.fill_rect(FRect::new(0.0, h - foot_h, w, foot_h));
    let fy = h - foot_h + ((foot_h - app.m_small) * 0.5).max(2.0);
    let hint = tr(
        lang,
        "Space — открыть папку · Enter — сохранить сюда · Esc — отмена",
    );
    app.texts
        .put(engine, &fonts.small, hint, 10.0, fy, theme.text, -1);
}

// ---------- main ----------

fn fetch_cli(args: &[String]) {
    let cfg = Config::load();
    if args.len() < 2 {
        eprintln!("usage: chud --fetch <site> <board> [thread]");
        return;
    }
    let site = &args[0];
    let board = &args[1];
    let scfg = match cfg.site_cfg(site) {
        Some(c) => c.clone(),
        None => {
            eprintln!(
                "unknown site {:?}; known: {:?}",
                site,
                cfg.sites.keys().collect::<Vec<_>>()
            );
            return;
        }
    };
    let http = match net::make_client(&cfg, site) {
        Ok((h, _)) => h,
        Err(e) => {
            eprintln!("{}", e);
            return;
        }
    };
    let s = sites::site_for(&scfg.kind);
    if args.len() >= 3 {
        let no: u64 = args[2].parse().unwrap_or(0);
        match s.thread(&http, &scfg, board, no) {
            Ok(th) => {
                println!(
                    "thread {} /{} subject={:?} posts={}",
                    th.no,
                    th.board,
                    th.subject,
                    th.posts.len()
                );
                for p in th.posts.iter().take(6) {
                    println!(
                        "  >>{} {} {} files={} :: {}",
                        p.no,
                        p.name,
                        p.date,
                        p.files.len(),
                        p.text
                            .replace('\n', " ")
                            .chars()
                            .take(90)
                            .collect::<String>()
                    );
                    if let Some(f) = p.files.first() {
                        println!("     file: {} (thumb {:?})", f.src, f.thumb);
                    }
                }
            }
            Err(e) => eprintln!("thread error: {}", e),
        }
        return;
    }
    if args.len() == 2 && args[1] == "boards" {
        match s.boards(&http, &scfg) {
            Ok(b) => {
                println!("{} boards", b.len());
                for x in b.iter().take(12) {
                    println!("  /{}/ {}", x.uri, x.title);
                }
            }
            Err(e) => eprintln!("boards error: {}", e),
        }
        return;
    }
    match s.catalog(&http, &scfg, board) {
        Ok(c) => {
            println!("/{}/: {} threads", board, c.len());
            for t in c.iter().take(8) {
                println!(
                    "  no={} r={} i={} sticky={} {:?}",
                    t.no,
                    t.replies,
                    t.images,
                    t.sticky,
                    t.title()
                );
            }
        }
        Err(e) => eprintln!("catalog error: {}", e),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s == "--fetch").unwrap_or(false) {
        fetch_cli(&args[1..]);
        return;
    }
    let cfg = Config::load();
    // `chud <link>` opens the thread (and selects the post) the web link points at.
    let link = match args.first() {
        Some(a) => match sites::parse_link(&cfg, a) {
            Some(l) => Some(l),
            None => {
                eprintln!("unknown thread link: {}", a);
                eprintln!("usage: chud [<thread link>] | chud --fetch <site> <board> [thread]");
                std::process::exit(2);
            }
        },
        None => None,
    };
    if let Err(e) = run_gui(cfg, link) {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}

/// Fonts installed right now, from fontconfig: (family, file). The first entry is the
/// built-in default ("по умолчанию", empty path). Nothing is hardcoded: the list is built
/// by asking fontconfig, and rebuilt every time the picker opens.
fn scan_fonts() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![("по умолчанию".to_string(), String::new())];
    let res = std::process::Command::new("fc-list")
        .args([
            "--format",
            "%{family[0]}\t%{style[0]}\t%{file}\t%{spacing}\n",
        ])
        .output();
    let Ok(op) = res else { return out };
    let text = String::from_utf8_lossy(&op.stdout);
    let mut fam: std::collections::BTreeMap<String, (i32, String)> =
        std::collections::BTreeMap::new();
    for line in text.lines() {
        let mut it = line.split('\t');
        let (Some(family), Some(style), Some(file), Some(spacing)) =
            (it.next(), it.next(), it.next(), it.next())
        else {
            continue;
        };
        let spacing = spacing.trim();
        if spacing != "100" && spacing != "90" {
            continue;
        }
        let family = family.trim();
        if family.is_empty() || family.to_lowercase().contains("emoji") {
            continue;
        }
        if !std::path::Path::new(file).exists() {
            continue;
        }
        let st = style.trim().to_lowercase();
        let score = if st == "regular" || st == "book" || st == "normal" || st == "roman" {
            0
        } else if st.contains("italic") || st.contains("oblique") {
            3
        } else if st.contains("bold") {
            2
        } else {
            1
        };
        let better = match fam.get(family) {
            Some((s, _)) => score < *s,
            None => true,
        };
        if better {
            fam.insert(family.to_string(), (score, file.to_string()));
        }
    }
    for (name, (_, path)) in fam {
        out.push((name, path));
    }
    out
}

/// Load the three UI fonts (small/body/bold) for the configured font path.
fn fc_match(query: &str) -> String {
    match std::process::Command::new("fc-match")
        .args(["-f", "%{file}", query])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => String::new(),
    }
}

fn load_ui_fonts(ctx: &ttf::Sdl3TtfContext, configured: &str) -> Result<Box<Fonts>, String> {
    let path = resolve_font(configured);
    let bold_path = path.replace("Regular", "Bold");
    let bold_path = if std::path::Path::new(&bold_path).exists() {
        bold_path
    } else {
        path.clone()
    };
    let mut small = ctx.load_font(&path, 13.0).map_err(|e| e.to_string())?;
    let mut body = ctx.load_font(&path, 16.0).map_err(|e| e.to_string())?;
    let mut bold = ctx.load_font(&bold_path, 19.0).map_err(|e| e.to_string())?;
    // the UI font may lack glyphs for some UI languages (Chinese): attach a
    // fontconfig match for those scripts as a fallback to all three sizes
    let emoji = {
        let ep = fc_match("emoji");
        if ep.is_empty() {
            None
        } else {
            ctx.load_font(&ep, 24.0).ok()
        }
    };
    let mut fallback = Vec::new();
    for lang in ["zh-cn"] {
        let fp = fc_match(&format!(":lang={}", lang));
        if fp.is_empty() || fp == path || fp == bold_path {
            continue;
        }
        if let (Ok(fs), Ok(fb), Ok(fbo)) = (
            ctx.load_font(&fp, 13.0),
            ctx.load_font(&fp, 16.0),
            ctx.load_font(&fp, 19.0),
        ) {
            let n0 = fallback.len();
            fallback.push(fs);
            let _ = small.add_fallback_font(&fallback[n0]);
            fallback.push(fb);
            let _ = body.add_fallback_font(&fallback[n0 + 1]);
            fallback.push(fbo);
            let _ = bold.add_fallback_font(&fallback[n0 + 2]);
        }
    }
    Ok(Box::new(Fonts {
        small,
        body,
        bold,
        fallback,
        emoji,
    }))
}

/// Pick the configured font, or autodetect a monospace font on this machine.
fn resolve_font(configured: &str) -> String {
    if !configured.is_empty() && std::path::Path::new(configured).exists() {
        return configured.to_string();
    }
    let candidates = [
        "/usr/share/fonts/TTF/IBMPlexMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/TTF/LiberationMono-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
        "/usr/share/fonts/TTF/NotoSansMono-Regular.ttf",
    ];
    for c in candidates {
        if std::path::Path::new(c).exists() {
            return c.to_string();
        }
    }
    // last resort: ask fontconfig
    if let Ok(out) = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "monospace"])
        .output()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() && std::path::Path::new(&p).exists() {
            return p;
        }
    }
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf".to_string()
}

fn run_gui(cfg: Config, link: Option<sites::ThreadLink>) -> Result<(), Box<dyn std::error::Error>> {
    let theme_idx = theme::index_of(&cfg.theme);
    let site = cfg.site.clone();

    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let window = video
        .window("chud", 1400, 880)
        .position(0, 0)
        .resizable()
        .build()?;
    video.text_input().start(&window);
    let mut canvas = window.into_canvas();
    let tc = canvas.texture_creator();
    let ttfctx = ttf::init()?;
    let mut fonts = load_ui_fonts(&ttfctx, &cfg.font)?;
    let mut cur_font_path = resolve_font(&cfg.font);
    let mut cur_font_cfg = cfg.font.clone();
    let mut sample_fonts: HashMap<String, ttf::Font> = HashMap::new();
    let engine = ttf::TextEngine::new(&tc)?;

    let (cmd_tx, ev_rx) = net::spawn();
    let mut app = App {
        theme_idx,
        site: site.clone(),
        sites_view: true,
        site_names: Vec::new(),
        site_idx: 0,
        boards: Vec::new(),
        board_idx: 0,
        board: None,
        catalog: Vec::new(),
        cat_idx: 0,
        thread: None,
        post_idx: 0,
        pending_post: None,
        focus: Focus::List,
        list_scroll: 0.0,
        thread_scroll: 0.0,
        status: String::new(),
        busy: 0,
        settings_open: false,
        settings_scroll: 0.0,
        settings_sel_last: usize::MAX,
        theme_pick_last: usize::MAX,
        set_hits: Vec::new(),
        theme_picker: false,
        theme_pick_idx: 0,
        theme_pick_scroll: 0.0,
        theme_picker_hits: Vec::new(),
        theme_picker_view: (0.0, 0.0, 0.0, 0.0),
        theme_pick_orig: 0,
        fonts_list: scan_fonts(),
        font_picker: false,
        font_pick_idx: 0,
        font_pick_scroll: 0.0,
        font_picker_hits: Vec::new(),
        font_pick_orig: String::new(),
        font_pick_last: usize::MAX,
        mouse: None,
        mouse_active: false,
        flags: Vec::new(),
        lang: Lang::parse(&cfg.lang).unwrap_or(Lang::En),
        lang_picker: false,
        lang_pick_idx: 0,
        lang_picker_hits: Vec::new(),
        lang_pick_orig: Lang::En,
        m_small: 17.0,
        m_body: 21.0,
        m_bold: 25.0,
        help_open: false,
        help_scroll: 0.0,
        viewer: None,
        attach: None,
        post_modal: None,
        save_modal: None,
        compose_modal: None,
        clipboard: video.clipboard(),
        modal_past: Vec::new(),
        ref_hits: Vec::new(),
        load_err: None,
        set_idx: 0,
        editing: None,
        cmdline: None,
        tv: None,
        tv_dirty: false,
        texts: Pool::default(),
        images: HashMap::new(),
        img_paths: HashMap::new(),
        img_bytes: Vec::new(),
        files: HashMap::new(),
        save_after: HashMap::new(),
        mpv: None,
        mpv_cur: None,
        video_want_play: None,
        pending: HashSet::new(),
        gg: false,
        cmd_tx,
        ev_rx,
        quit: false,
        cfg,
    };
    app.set_metrics(&fonts);
    app.init_sites();
    if let Some(l) = link {
        app.open_link(l);
    }
    if let Some((err, bak)) = config::last_load_issue() {
        app.status = tf(
            app.lang,
            "config.json не разобран ({err}); взяты дефолты, старый файл сохранён как {bak}",
            &[("err", &err), ("bak", &bak)],
        );
    }

    let mut pump = sdl.event_pump()?;
    'run: loop {
        // poll the external-editor compose file
        poll_compose(&mut app);
        // drain network events
        while let Ok(ev) = app.ev_rx.try_recv() {
            app.handle_event(ev);
        }
        if app.quit {
            break 'run;
        }
        // live font preview: reload the UI fonts whenever cfg.font changes
        let want_font = resolve_font(&app.cfg.font);
        if want_font != cur_font_path || app.cfg.font != cur_font_cfg {
            match load_ui_fonts(&ttfctx, &app.cfg.font) {
                Ok(f) => {
                    fonts = f;
                    cur_font_path = want_font;
                    cur_font_cfg = app.cfg.font.clone();
                    app.set_metrics(&fonts);
                    app.texts = Pool::default();
                    app.tv = None;
                    app.tv_dirty = true;
                }
                Err(e) => {
                    app.status = tf(
                        app.lang,
                        "шрифт не загрузился: {e}",
                        &[("e", &e.to_string())],
                    );
                    app.cfg.font = cur_font_cfg.clone();
                }
            }
        }
        if !app.img_bytes.is_empty() {
            let batch: Vec<(String, Vec<u8>)> = std::mem::take(&mut app.img_bytes);
            for (url, bytes) in batch {
                if let Some(tex) = load_bytes_tex(&tc, &url, &bytes) {
                    let (p, _) = img_temp_path(&url);
                    app.img_paths.insert(url.clone(), p.display().to_string());
                    app.images.insert(url.clone(), tex);
                } else {
                    app.status = tf(
                        app.lang,
                        "не удалось декодировать картинку: {url}",
                        &[("url", &url)],
                    );
                }
            }
        }
        // events
        for ev in pump.poll_iter() {
            match ev {
                Event::Quit { .. } => break 'run,
                Event::KeyDown {
                    keycode: Some(k),
                    keymod,
                    repeat,
                    ..
                } => {
                    app.mouse_active = false;
                    if app.editing.is_some() {
                        handle_edit_key(&mut app, k);
                        continue;
                    }
                    if app.cmdline.is_some() {
                        handle_cmd_key(&mut app, k);
                        continue;
                    }
                    if app.compose_modal.is_some() {
                        match k {
                            Keycode::Escape => cancel_compose(&mut app),
                            _ => {}
                        }
                        continue;
                    }
                    if app.post_modal.is_some() {
                        let n = app
                            .post_modal
                            .as_ref()
                            .map(|m| {
                                let no = m.cur();
                                app.thread
                                    .as_ref()
                                    .and_then(|t| t.posts.iter().find(|p| p.no == no))
                                    .map(|p| post_entries(&app, p).len())
                                    .unwrap_or(0)
                            })
                            .unwrap_or(0);
                        let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
                        match k {
                            Keycode::Escape | Keycode::H | Keycode::Backspace => {
                                post_modal_back(&mut app)
                            }
                            Keycode::Q => {
                                app.post_modal = None;
                                restore_past(&mut app);
                            }
                            Keycode::Return | Keycode::O | Keycode::Space => {
                                open_post_modal_entry(&mut app)
                            }
                            Keycode::Y => copy_post_modal_link(&mut app),
                            Keycode::J | Keycode::Down => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    if m.idx + 1 < n {
                                        m.idx += 1;
                                    }
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    if m.idx > 0 {
                                        m.idx -= 1;
                                    }
                                }
                            }
                            Keycode::PageDown => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    let step = (m.view_h * 0.8).max(40.0);
                                    m.scroll = (m.scroll + step).min(m.max_scroll);
                                }
                            }
                            Keycode::PageUp => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    let step = (m.view_h * 0.8).max(40.0);
                                    m.scroll = (m.scroll - step).max(0.0);
                                }
                            }
                            Keycode::D if ctrl => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    let step = (m.view_h * 0.8).max(40.0);
                                    m.scroll = (m.scroll + step).min(m.max_scroll);
                                }
                            }
                            Keycode::U if ctrl => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    let step = (m.view_h * 0.8).max(40.0);
                                    m.scroll = (m.scroll - step).max(0.0);
                                }
                            }
                            Keycode::Home => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    m.scroll = 0.0;
                                }
                            }
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                if let Some(m) = app.post_modal.as_mut() {
                                    m.scroll = m.max_scroll;
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.attach.is_some() {
                        let n = app.attach.as_ref().map(|a| a.items.len()).unwrap_or(0);
                        match k {
                            Keycode::Escape | Keycode::Q | Keycode::H => {
                                app.attach = None;
                                restore_past(&mut app);
                            }
                            Keycode::Return | Keycode::O => {
                                if let Some(i) = app.attach.as_ref().map(|a| a.idx) {
                                    open_attachment(&mut app, i);
                                }
                            }
                            Keycode::J | Keycode::Down => {
                                if let Some(a) = app.attach.as_mut() {
                                    if a.idx + 1 < n {
                                        a.idx += 1;
                                    }
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if let Some(a) = app.attach.as_mut() {
                                    if a.idx > 0 {
                                        a.idx -= 1;
                                    }
                                }
                            }
                            Keycode::PageDown => {
                                if let Some(a) = app.attach.as_mut() {
                                    a.idx = (a.idx + 5).min(n.saturating_sub(1));
                                }
                            }
                            Keycode::PageUp => {
                                if let Some(a) = app.attach.as_mut() {
                                    a.idx = a.idx.saturating_sub(5);
                                }
                            }
                            Keycode::Home => {
                                if let Some(a) = app.attach.as_mut() {
                                    a.idx = 0;
                                }
                            }
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                if let Some(a) = app.attach.as_mut() {
                                    a.idx = n.saturating_sub(1);
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.save_modal.is_some() {
                        let n = app.save_modal.as_ref().map(|m| m.rows.len()).unwrap_or(0);
                        match k {
                            Keycode::Escape | Keycode::Q => app.save_modal = None,
                            Keycode::Return | Keycode::O => {
                                if let Some(i) = app.save_modal.as_ref().map(|m| m.idx) {
                                    if let Some(m) = app.save_modal.take() {
                                        let dest = m.dest(i);
                                        save_current_image(&mut app, &dest);
                                    }
                                }
                            }
                            Keycode::Space | Keycode::L | Keycode::Right => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    let i = m.idx;
                                    m.open(i);
                                }
                            }
                            Keycode::Backspace | Keycode::Left => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    m.up();
                                }
                            }
                            Keycode::J | Keycode::Down => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    if m.idx + 1 < n {
                                        m.idx += 1;
                                    }
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    if m.idx > 0 {
                                        m.idx -= 1;
                                    }
                                }
                            }
                            Keycode::PageDown => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    m.idx = (m.idx + 5).min(n.saturating_sub(1));
                                }
                            }
                            Keycode::PageUp => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    m.idx = m.idx.saturating_sub(5);
                                }
                            }
                            Keycode::Home => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    m.idx = 0;
                                }
                            }
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                if let Some(m) = app.save_modal.as_mut() {
                                    m.idx = n.saturating_sub(1);
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.viewer.is_some() {
                        let mut next: Option<String> = None;
                        let cur_video = app
                            .viewer
                            .as_ref()
                            .and_then(|v| v.items.get(v.idx))
                            .map(|i| i.video)
                            .unwrap_or(false);
                        match k {
                            Keycode::Escape | Keycode::Q | Keycode::H => {
                                stop_mpv(&mut app);
                                app.viewer = None;
                                restore_past(&mut app);
                            }
                            Keycode::Return | Keycode::O => {
                                if cur_video {
                                    request_play(&mut app);
                                    continue;
                                }
                                stop_mpv(&mut app);
                                app.viewer = None;
                                restore_past(&mut app);
                            }
                            Keycode::Space => {
                                if cur_video {
                                    request_play(&mut app);
                                }
                            }
                            Keycode::N | Keycode::J | Keycode::Down | Keycode::Right => {
                                if let Some(v) = app.viewer.as_mut() {
                                    if v.idx + 1 < v.items.len() {
                                        v.idx += 1;
                                        next = Some(v.items[v.idx].url.clone());
                                    }
                                }
                            }
                            Keycode::P | Keycode::K | Keycode::Up | Keycode::Left => {
                                if let Some(v) = app.viewer.as_mut() {
                                    if v.idx > 0 {
                                        v.idx -= 1;
                                        next = Some(v.items[v.idx].url.clone());
                                    }
                                }
                            }
                            Keycode::Y => {
                                if keymod.contains(Mod::LSHIFTMOD) {
                                    open_save_modal(&mut app);
                                } else {
                                    copy_current_image(&mut app);
                                }
                            }
                            Keycode::Semicolon if keymod.contains(Mod::LSHIFTMOD) => {
                                app.cmdline = Some(String::new());
                            }
                            _ => {}
                        }
                        if next.is_some() {
                            activate_viewer(&mut app);
                        }
                        continue;
                    }
                    if app.lang_picker {
                        let n = i18n::LANGS.len();
                        match k {
                            Keycode::Escape | Keycode::Q => close_lang_picker(&mut app, false),
                            Keycode::Return | Keycode::O => close_lang_picker(&mut app, true),
                            Keycode::J | Keycode::Down => {
                                let i = app.lang_pick_idx + 1;
                                if i < n {
                                    lang_picker_preview(&mut app, i);
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if app.lang_pick_idx > 0 {
                                    let i = app.lang_pick_idx - 1;
                                    lang_picker_preview(&mut app, i);
                                }
                            }
                            Keycode::Home => lang_picker_preview(&mut app, 0),
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                lang_picker_preview(&mut app, n.saturating_sub(1))
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.font_picker {
                        let n = app.fonts_list.len();
                        match k {
                            Keycode::Escape | Keycode::Q => close_font_picker(&mut app, false),
                            Keycode::Return | Keycode::O => close_font_picker(&mut app, true),
                            Keycode::J | Keycode::Down => {
                                let i = app.font_pick_idx + 1;
                                if i < n {
                                    font_picker_preview(&mut app, i);
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if app.font_pick_idx > 0 {
                                    let i = app.font_pick_idx - 1;
                                    font_picker_preview(&mut app, i);
                                }
                            }
                            Keycode::PageDown => {
                                let i = app.font_pick_idx + 8;
                                font_picker_preview(&mut app, i);
                            }
                            Keycode::PageUp => {
                                let i = app.font_pick_idx.saturating_sub(8);
                                font_picker_preview(&mut app, i);
                            }
                            Keycode::Home => font_picker_preview(&mut app, 0),
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                font_picker_preview(&mut app, n.saturating_sub(1))
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.theme_picker {
                        let n = theme::THEMES.len();
                        match k {
                            Keycode::Escape | Keycode::Q => close_theme_picker(&mut app, false),
                            Keycode::Return | Keycode::O => close_theme_picker(&mut app, true),
                            Keycode::J | Keycode::Down => {
                                let i = app.theme_pick_idx + 1;
                                if i < n {
                                    picker_preview(&mut app, i);
                                }
                            }
                            Keycode::K | Keycode::Up => {
                                if app.theme_pick_idx > 0 {
                                    let i = app.theme_pick_idx - 1;
                                    picker_preview(&mut app, i);
                                }
                            }
                            Keycode::PageDown => {
                                let i = app.theme_pick_idx + 8;
                                picker_preview(&mut app, i);
                            }
                            Keycode::PageUp => {
                                let i = app.theme_pick_idx.saturating_sub(8);
                                picker_preview(&mut app, i);
                            }
                            Keycode::Home => picker_preview(&mut app, 0),
                            Keycode::G if keymod.contains(Mod::LSHIFTMOD) => {
                                picker_preview(&mut app, n.saturating_sub(1))
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if app.help_open {
                        match k {
                            Keycode::Escape | Keycode::Q | Keycode::Question => {
                                app.help_open = false;
                                app.help_scroll = 0.0;
                            }
                            Keycode::Slash if keymod.contains(Mod::LSHIFTMOD) => {
                                app.help_open = false;
                                app.help_scroll = 0.0;
                            }
                            Keycode::J | Keycode::Down => app.help_scroll += 56.0,
                            Keycode::K | Keycode::Up => {
                                app.help_scroll = (app.help_scroll - 56.0).max(0.0)
                            }
                            Keycode::PageDown | Keycode::Space => app.help_scroll += 320.0,
                            Keycode::PageUp => app.help_scroll = (app.help_scroll - 320.0).max(0.0),
                            Keycode::Home => app.help_scroll = 0.0,
                            _ => {}
                        }
                        continue;
                    }
                    if app.settings_open {
                        match k {
                            Keycode::Escape | Keycode::Q => {
                                app.settings_open = false;
                                app.editing = None;
                                app.theme_picker = false;
                                app.font_picker = false;
                                app.lang_picker = false;
                                app.cfg.save();
                                app.theme_idx = theme::index_of(&app.cfg.theme);
                                app.lang = Lang::parse(&app.cfg.lang).unwrap_or(Lang::En);
                                app.tv_dirty = true;
                            }
                            Keycode::J | Keycode::Down => {
                                let last = settings_fields(&app).len().saturating_sub(1);
                                app.set_idx = (app.set_idx + 1).min(last);
                            }
                            Keycode::K | Keycode::Up => {
                                app.set_idx = app.set_idx.saturating_sub(1);
                            }
                            Keycode::Return | Keycode::E => {
                                let fields = settings_fields(&app);
                                let idx = app.set_idx.min(fields.len().saturating_sub(1));
                                app.set_idx = idx;
                                match fields[idx].0.as_str() {
                                    "proxy_all" => {
                                        // boolean: Enter just flips it
                                        app.cfg.proxy_all = !app.cfg.proxy_all;
                                        app.cfg.save();
                                        app.status =
                                            format!("proxy_all: {}", on_off(app.cfg.proxy_all));
                                    }
                                    "theme" => open_theme_picker(&mut app),
                                    "font" => open_font_picker(&mut app),
                                    "lang" => open_lang_picker(&mut app),
                                    _ => app.editing = Some(fields[idx].1.clone()),
                                }
                            }
                            Keycode::T => cycle_theme(&mut app, 1),
                            Keycode::Tab => cycle_theme(&mut app, 1),
                            _ => {}
                        }
                        continue;
                    }
                    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
                    if ctrl {
                        match k {
                            Keycode::D => scroll_half(&mut app, true),
                            Keycode::U => scroll_half(&mut app, false),
                            _ => {}
                        }
                        continue;
                    }
                    match k {
                        Keycode::Q => break 'run,
                        Keycode::Colon => app.cmdline = Some(String::new()),
                        Keycode::Semicolon if keymod.contains(Mod::LSHIFTMOD) => {
                            app.cmdline = Some(String::new())
                        }
                        Keycode::S => {
                            app.settings_open = true;
                            app.set_idx = 0;
                        }
                        Keycode::Question => {
                            app.help_open = !app.help_open;
                            app.help_scroll = 0.0;
                        }
                        Keycode::Slash if keymod.contains(Mod::LSHIFTMOD) => {
                            app.help_open = !app.help_open;
                            app.help_scroll = 0.0;
                        }
                        Keycode::I => open_compose(&mut app),
                        Keycode::Y => copy_thread_link(&mut app),
                        Keycode::T => {
                            if keymod.contains(Mod::LSHIFTMOD) {
                                cycle_theme(&mut app, -1)
                            } else {
                                cycle_theme(&mut app, 1)
                            }
                        }
                        Keycode::J | Keycode::Down => move_selection(&mut app, 1),
                        Keycode::K | Keycode::Up => move_selection(&mut app, -1),
                        Keycode::G => {
                            if keymod.contains(Mod::LSHIFTMOD) {
                                goto_edge(&mut app, true);
                                app.gg = false;
                            } else if app.gg {
                                goto_edge(&mut app, false);
                                app.gg = false;
                            } else {
                                app.gg = true;
                            }
                        }
                        Keycode::Return | Keycode::O => open_selected(&mut app),
                        Keycode::H | Keycode::Escape | Keycode::Backspace => go_back(&mut app),
                        Keycode::Tab => {
                            app.focus = if app.focus == Focus::List {
                                Focus::Thread
                            } else {
                                Focus::List
                            }
                        }
                        Keycode::B => {
                            app.focus = Focus::List;
                            app.board = None;
                            app.catalog.clear();
                            app.thread = None;
                            app.tv = None;
                            app.list_scroll = 0.0;
                            app.modal_past.clear();
                            app.sites_view = true;
                            app.site_idx = app
                                .site_names
                                .iter()
                                .position(|n| n == &app.site)
                                .unwrap_or(0);
                            app.status = String::new();
                        }
                        Keycode::R => refresh(&mut app),
                        _ => {}
                    }
                }
                Event::MouseMotion {
                    x, y, xrel, yrel, ..
                } => {
                    // a synthetic/initial motion event (no movement) must not
                    // activate hover, otherwise the tooltip jumps at the pointer
                    let moved = xrel != 0.0 || yrel != 0.0;
                    handle_mouse_move(&mut app, x, y, moved);
                }
                Event::MouseButtonDown {
                    x, y, mouse_btn, ..
                } => {
                    if mouse_btn == MouseButton::Left {
                        handle_mouse_click(&mut app, x, y);
                    }
                }
                Event::MouseWheel { y, .. } => {
                    handle_mouse_wheel(&mut app, y);
                }
                Event::TextInput { text, .. } => {
                    if let Some(buf) = app.editing.as_mut() {
                        buf.push_str(&text);
                    } else if let Some(buf) = app.cmdline.as_mut() {
                        // the key that opened the command line (`:` / Shift+`;`)
                        // also produces a TextInput event for its own character
                        if !(buf.is_empty() && text == ":") {
                            buf.push_str(&text);
                        }
                    }
                }
                _ => {}
            }
        }

        // ---------- draw ----------
        let (w, h) = canvas.output_size()?;
        let (w, h) = (w as f32, h as f32);
        let theme = app.theme();
        let head_h = app.head_h();
        let foot_h = app.foot_h();
        // the footer's height participates in the body layout, compute it before anything
        canvas.set_draw_color(col(theme.bg));
        canvas.clear();
        // header
        canvas.set_draw_color(col(theme.sub_alt));
        let _ = canvas.fill_rect(FRect::new(0.0, 0.0, w, head_h));
        let head = if app.sites_view {
            tf(
                app.lang,
                "chud · сайты ({n})",
                &[("n", &app.site_names.len().to_string())],
            )
        } else {
            match (&app.board, &app.thread) {
                (_, Some(th)) if app.focus == Focus::Thread || w >= 1100.0 => format!(
                    "{} · /{}/ · thread {} · {}",
                    app.site,
                    if th.board.is_empty() {
                        app.board.clone().unwrap_or_default()
                    } else {
                        th.board.clone()
                    },
                    th.no,
                    th.title()
                ),
                (Some(b), _) => format!("{} · /{}/ · catalog", app.site, b),
                _ => format!("{} · boards", app.site),
            }
        };
        app.texts.begin();
        let th_name = if app.sites_view {
            app.theme().name.to_string()
        } else {
            format!("{} · {}", app.theme().name, app.site)
        };
        let (tw, _) = app.texts.put(
            &engine,
            &fonts.small,
            &th_name,
            -10000.0,
            8.0,
            theme.sub,
            -1,
        );
        // truncate the title by measured width so it never overlaps the right label
        let avail = (w - 12.0 - tw as f32 - 30.0).max(40.0);
        let mut head = head;
        let mut cut = false;
        while head.chars().count() > 2 {
            let (hw, _) = app.texts.put(
                &engine,
                &fonts.bold,
                &head,
                -10000.0,
                -10000.0,
                theme.main,
                -1,
            );
            if (hw as f32) <= avail {
                break;
            }
            head.pop();
            cut = true;
        }
        if cut {
            head.push('…');
        }
        let head_dy = ((head_h - app.m_bold) * 0.5).max(1.0);
        let name_dy = ((head_h - app.m_small) * 0.5).max(1.0);
        app.texts
            .put(&engine, &fonts.bold, &head, 12.0, head_dy, theme.main, -1);
        app.texts.put(
            &engine,
            &fonts.small,
            &th_name,
            w - tw as f32 - 12.0,
            name_dy,
            theme.sub,
            -1,
        );

        let body_y = head_h;
        let body_h = h - head_h - foot_h;
        let _ = tw;

        if app.settings_open {
            draw_settings(
                &mut app,
                &engine,
                &fonts,
                &mut canvas,
                0.0,
                body_y,
                w,
                body_h,
            );
        } else {
            let wide = w >= 1100.0;
            let list_w = if wide { (w * 0.40).max(360.0) } else { w };
            let list_x = 0.0f32;
            let thread_x = list_w + 1.0;
            let thread_w = w - thread_x;

            // ---- list pane ----
            let draw_list = wide || app.focus == Focus::List || app.thread.is_none();
            if draw_list {
                canvas.set_clip_rect(Some(Rect::new(
                    list_x as i32,
                    body_y as i32,
                    list_w as u32,
                    body_h as u32,
                )));
                if app.sites_view {
                    let row = app.site_row();
                    let sel_y = body_y - app.list_scroll + app.site_idx as f32 * row;
                    if app.site_idx < app.site_names.len() {
                        canvas.set_draw_color(col(theme.sub_alt));
                        let _ =
                            canvas.fill_rect(FRect::new(list_x, sel_y, list_w - 2.0, row - 2.0));
                        canvas.set_draw_color(col(theme.main));
                        let _ = canvas.fill_rect(FRect::new(list_x, sel_y, 3.0, row - 2.0));
                    }
                    draw_sites(&mut app, &engine, &fonts, list_x, body_y, list_w, body_h);
                } else if app.board.is_some() {
                    // selection highlight for catalog rows
                    let row = app.cat_row();
                    let sel_y = body_y - app.list_scroll + app.cat_idx as f32 * row;
                    if app.cat_idx < app.catalog.len() {
                        canvas.set_draw_color(col(theme.sub_alt));
                        let _ =
                            canvas.fill_rect(FRect::new(list_x, sel_y, list_w - 2.0, row - 2.0));
                        canvas.set_draw_color(col(theme.main));
                        let _ = canvas.fill_rect(FRect::new(list_x, sel_y, 3.0, row - 2.0));
                    }
                    draw_catalog(
                        &mut app,
                        &engine,
                        &fonts,
                        &mut canvas,
                        list_x,
                        body_y,
                        list_w,
                        body_h,
                    );
                } else {
                    let row = app.board_row();
                    let sel_y = body_y - app.list_scroll + app.board_idx as f32 * row;
                    if app.board_idx < app.boards.len() {
                        canvas.set_draw_color(col(theme.sub_alt));
                        let _ =
                            canvas.fill_rect(FRect::new(list_x, sel_y, list_w - 2.0, row - 1.0));
                        canvas.set_draw_color(col(theme.main));
                        let _ = canvas.fill_rect(FRect::new(list_x, sel_y, 3.0, row - 1.0));
                    }
                    if app.boards.is_empty() {
                        draw_boards_msg(&mut app, &engine, &fonts, list_x, body_y, list_w, body_h);
                    } else {
                        draw_boards(&mut app, &engine, &fonts, list_x, body_y, list_w, body_h);
                    }
                }
                canvas.set_clip_rect(None);
            }
            // ---- thread pane ----
            if app.thread.is_some()
                && (wide || app.focus == Focus::Thread || !wide && app.board.is_some() && false)
            {
                if wide {
                    canvas.set_draw_color(col_a(theme.sub, 110));
                    let _ = canvas.fill_rect(FRect::new(list_w, body_y, 1.0, body_h));
                }
                let (tx, tw_, ty, thh) = if wide {
                    (thread_x, thread_w, body_y, body_h)
                } else {
                    (0.0, w, body_y, body_h)
                };
                canvas.set_clip_rect(Some(Rect::new(
                    tx as i32, ty as i32, tw_ as u32, thh as u32,
                )));
                draw_thread(
                    &mut app,
                    &engine,
                    &fonts,
                    &mut canvas,
                    tx,
                    ty,
                    tw_,
                    thh,
                    (tw_ as i32) - 4,
                );
                canvas.set_clip_rect(None);
            }
        }

        // footer
        canvas.set_draw_color(col(theme.sub_alt));
        let _ = canvas.fill_rect(FRect::new(0.0, h - foot_h, w, foot_h));
        let fy = h - foot_h + ((foot_h - app.m_small) * 0.5).max(2.0);
        app.texts.begin();
        if let Some(cmd) = &app.cmdline {
            let s = format!(":{}", cmd);
            app.texts
                .put(&engine, &fonts.small, &s, 10.0, fy, theme.main, -1);
        } else if let Some(buf) = &app.editing {
            let s = format!("> {}", buf);
            app.texts
                .put(&engine, &fonts.small, &s, 10.0, fy, theme.main, -1);
        } else {
            // status line: current status only, no permanent help text
            let st = if app.sites_view {
                if app.status.is_empty() {
                    tr(app.lang, "выберите сайт").to_string()
                } else {
                    app.status.clone()
                }
            } else if app.status.is_empty() {
                format!("{} · {} boards", app.site, app.boards.len())
            } else {
                app.status.clone()
            };
            // tiny right-hand mention of the help screen (hidden if there is no room)
            let hint_help = tr(app.lang, "? — справка");
            let (hint_w, _) = app.texts.put(
                &engine,
                &fonts.small,
                hint_help,
                -10000.0,
                -10000.0,
                theme.sub,
                -1,
            );
            let show_hint = w >= hint_w as f32 + 140.0;
            let hint_reserve = if show_hint { hint_w as f32 + 24.0 } else { 0.0 };
            let mut st: String = st;
            let maxw = (w - 24.0 - hint_reserve).max(120.0);
            let mut cut = false;
            while st.chars().count() > 4 {
                let (sw, _) =
                    app.texts
                        .put(&engine, &fonts.small, &st, -10000.0, fy, theme.sub, -1);
                if (sw as f32) <= maxw {
                    break;
                }
                st.pop();
                cut = true;
            }
            if cut {
                st.pop();
                st.push('…');
            }
            let (sw, _) = app
                .texts
                .put(&engine, &fonts.small, &st, 10.0, fy, theme.text, -1);
            if show_hint && (sw as f32) <= maxw {
                app.texts.put(
                    &engine,
                    &fonts.small,
                    hint_help,
                    w - hint_w as f32 - 10.0,
                    fy,
                    theme.sub,
                    -1,
                );
            }
        }

        // modals
        if app.help_open {
            app.texts.begin();
            draw_help(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.viewer.is_some() {
            app.texts.begin();
            draw_viewer(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.attach.is_some() {
            app.texts.begin();
            draw_attach_modal(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.post_modal.is_some() {
            app.texts.begin();
            draw_post_modal(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.compose_modal.is_some() {
            app.texts.begin();
            draw_compose_modal(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.save_modal.is_some() {
            draw_save_modal(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.theme_picker {
            draw_theme_picker(&mut app, &engine, &fonts, &mut canvas, w, h);
        }
        if app.font_picker {
            app.texts.begin();
            draw_font_picker(
                &mut app,
                &engine,
                &fonts,
                &mut canvas,
                &ttfctx,
                &mut sample_fonts,
                w,
                h,
            );
        }
        if app.lang_picker {
            app.texts.begin();
            draw_lang_picker(&mut app, &engine, &fonts, &mut canvas, w, h);
        }

        canvas.present();
        std::thread::sleep(Duration::from_millis(16));
    }
    stop_mpv(&mut app);
    Ok(())
}

// ---------- actions ----------

fn cycle_theme(app: &mut App, dir: i32) {
    let n = theme::THEMES.len() as i32;
    app.theme_idx = ((app.theme_idx as i32 + dir).rem_euclid(n)) as usize;
    app.cfg.theme = theme::THEMES[app.theme_idx].name.to_string();
    app.cfg.save();
    app.tv_dirty = true;
    app.status = tf(app.lang, "тема: {name}", &[("name", &app.cfg.theme)]);
}

fn move_selection(app: &mut App, delta: i32) {
    app.gg = false;
    match app.focus {
        Focus::List => {
            if app.sites_view {
                if app.site_names.is_empty() {
                    return;
                }
                let i = app.site_idx as i32 + delta;
                app.site_idx = i.clamp(0, app.site_names.len() as i32 - 1) as usize;
            } else if app.board.is_some() {
                if app.catalog.is_empty() {
                    return;
                }
                let i = app.cat_idx as i32 + delta;
                app.cat_idx = i.clamp(0, app.catalog.len() as i32 - 1) as usize;
            } else {
                if app.boards.is_empty() {
                    return;
                }
                let i = app.board_idx as i32 + delta;
                app.board_idx = i.clamp(0, app.boards.len() as i32 - 1) as usize;
            }
        }
        Focus::Thread => {
            let n = app.thread.as_ref().map(|t| t.posts.len()).unwrap_or(0);
            if n == 0 {
                return;
            }
            let i = app.post_idx as i32 + delta;
            app.post_idx = i.clamp(0, n as i32 - 1) as usize;
        }
    }
}

fn goto_edge(app: &mut App, bottom: bool) {
    match app.focus {
        Focus::List => {
            if app.sites_view {
                app.site_idx = if bottom {
                    app.site_names.len().saturating_sub(1)
                } else {
                    0
                };
            } else if app.board.is_some() {
                app.cat_idx = if bottom {
                    app.catalog.len().saturating_sub(1)
                } else {
                    0
                };
            } else {
                app.board_idx = if bottom {
                    app.boards.len().saturating_sub(1)
                } else {
                    0
                };
            }
        }
        Focus::Thread => {
            let n = app.thread.as_ref().map(|t| t.posts.len()).unwrap_or(0);
            app.post_idx = if bottom { n.saturating_sub(1) } else { 0 };
        }
    }
}

fn scroll_half(app: &mut App, down: bool) {
    let d = if down { 1 } else { -1 };
    let n = app.thread.as_ref().map(|t| t.posts.len()).unwrap_or(0);
    let step = 6i32 * d;
    app.post_idx = (app.post_idx as i32 + step).clamp(0, (n as i32 - 1).max(0)) as usize;
}

/// Every file of every post in the open thread, in viewer order.
fn viewer_items(app: &App) -> Vec<ViewItem> {
    let mut items: Vec<ViewItem> = Vec::new();
    let th = match &app.thread {
        Some(t) => t,
        None => return items,
    };
    for p in &th.posts {
        for f in &p.files {
            let url = if f.src.is_empty() {
                f.thumb.clone().unwrap_or_default()
            } else {
                f.src.clone()
            };
            if url.is_empty() {
                continue;
            }
            let name = if f.name.is_empty() {
                tr(app.lang, "файл").to_string()
            } else {
                f.name.clone()
            };
            let mut meta = Vec::new();
            if f.w > 0 && f.h > 0 {
                meta.push(format!("{}×{}", f.w, f.h));
            }
            if f.size > 0 {
                meta.push(format!("{:.0} KB", f.size as f32 / 1024.0));
            }
            let thumb = f.thumb.clone().unwrap_or_default();
            items.push(ViewItem {
                url,
                name,
                meta: meta.join(" · "),
                thumb,
                video: file_is_video(f),
            });
        }
    }
    items
}

fn post_file_url(f: &FileRef) -> String {
    if f.src.is_empty() {
        f.thumb.clone().unwrap_or_default()
    } else {
        f.src.clone()
    }
}

fn post_file_meta(f: &FileRef) -> String {
    let mut meta = Vec::new();
    if f.w > 0 && f.h > 0 {
        meta.push(format!("{}×{}", f.w, f.h));
    }
    if f.size > 0 {
        meta.push(format!("{:.0} KB", f.size as f32 / 1024.0));
    }
    meta.join(" · ")
}

/// First index in the thread-wide viewer list that belongs to `post_no`'s files.
fn viewer_base_of(app: &App, post_no: u64) -> usize {
    let th = match &app.thread {
        Some(t) => t,
        None => return 0,
    };
    let mut base = 0usize;
    for p in &th.posts {
        if p.no == post_no {
            break;
        }
        for f in &p.files {
            if !post_file_url(f).is_empty() {
                base += 1;
            }
        }
    }
    base
}

/// First non-empty line of a post, for the one-line preview of a `>>no` entry.
fn post_snippet(p: &Post, max_chars: usize) -> String {
    let line = p
        .text
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    line.chars().take(max_chars).collect()
}

/// Attachments (files) and quoted posts (`>>no`) of one post, in that order.
fn post_entries(app: &App, post: &Post) -> Vec<AttachItem> {
    let lang = app.lang;
    let th = app.thread.as_ref();
    let mut items: Vec<AttachItem> = Vec::new();
    let mut k = viewer_base_of(app, post.no);
    for f in &post.files {
        let url = post_file_url(f);
        if url.is_empty() {
            continue;
        }
        let name = if f.name.is_empty() {
            tr(lang, "файл").to_string()
        } else {
            f.name.clone()
        };
        let thumb = f.thumb.clone().unwrap_or_else(|| url.clone());
        items.push(AttachItem {
            target: AttachTarget::File { view_idx: k },
            thumb,
            name,
            meta: post_file_meta(f),
        });
        k += 1;
    }
    for no in &post.refs {
        if *no == post.no {
            continue;
        }
        let found = th.and_then(|t| t.posts.iter().find(|p| p.no == *no));
        let meta = match found {
            Some(p) => post_snippet(p, 80),
            None => tr(lang, "пост не найден в этом треде").to_string(),
        };
        items.push(AttachItem {
            target: AttachTarget::Post { no: *no },
            thumb: String::new(),
            name: format!(">>{}", no),
            meta,
        });
    }
    items
}

/// Suspend the currently open attach/post layer so the next layer can be put
/// on top of it; `restore_past` brings it back when that layer closes.
fn suspend_modal(app: &mut App) {
    if let Some(a) = app.attach.take() {
        app.modal_past.push(PastModal::Attach(a));
    }
    if let Some(m) = app.post_modal.take() {
        app.modal_past.push(PastModal::Post(m));
    }
}

/// Restore the layer underneath after the top one closed.
fn restore_past(app: &mut App) {
    match app.modal_past.pop() {
        Some(PastModal::Attach(a)) => app.attach = Some(a),
        Some(PastModal::Post(m)) => app.post_modal = Some(m),
        None => {}
    }
}

/// Show one file of the thread-wide viewer list in the image viewer (preview),
/// keeping the modal layer underneath so Esc returns to it.
fn open_viewer_file(app: &mut App, view_idx: usize) {
    let items = viewer_items(app);
    if view_idx >= items.len() {
        return;
    }
    app.viewer = Some(Viewer {
        items,
        idx: view_idx,
    });
    activate_viewer(app);
}

/// Show the attachment picker for one post (files with thumbnails, then `>>no`
/// quoted posts) with row `start_idx` selected; a single entry is opened at
/// once. Used from the thread (`start_idx == 0`) and from the post modal.
fn open_entries_picker(app: &mut App, post: &Post, start_idx: usize, from_modal: bool) {
    let entries = post_entries(app, post);
    if entries.is_empty() {
        app.status = tr(app.lang, "в этом посте нет вложений и ссылок").into();
        return;
    }
    if entries.len() == 1 {
        match entries[0].target.clone() {
            AttachTarget::File { view_idx } => {
                if from_modal {
                    suspend_modal(app);
                }
                open_viewer_file(app, view_idx);
            }
            AttachTarget::Post { no } => {
                if from_modal {
                    post_modal_follow(app, no);
                } else {
                    open_post_modal(app, no);
                }
            }
        }
        return;
    }
    if from_modal {
        suspend_modal(app);
    }
    for it in &entries {
        if !it.thumb.is_empty() {
            app.request_image(&it.thumb);
        }
    }
    let idx = start_idx.min(entries.len() - 1);
    app.attach = Some(AttachModal {
        items: entries,
        idx,
        scroll: 0.0,
        last: usize::MAX,
        hits: Vec::new(),
    });
}

/// Open a post's files and quoted posts from the thread view: one entry opens
/// at once, several show the attachment picker.
fn open_post_attachments(app: &mut App) {
    if app.focus != Focus::Thread {
        app.status = tr(
            app.lang,
            "картинки открываются в треде: откройте тред и нажмите Enter на посте",
        )
        .into();
        return;
    }
    let post = match app.thread.as_ref().and_then(|t| t.posts.get(app.post_idx)) {
        Some(p) => p.clone(),
        None => return,
    };
    open_entries_picker(app, &post, 0, false);
}

/// Open the chosen attachment (from the picker): a file in the image viewer,
/// a `>>no` reference in the post modal. The picker stays suspended underneath.
fn open_attachment(app: &mut App, idx: usize) {
    let target = match app.attach.as_ref().and_then(|a| a.items.get(idx)) {
        Some(it) => it.target.clone(),
        None => return,
    };
    match target {
        AttachTarget::File { view_idx } => {
            suspend_modal(app);
            open_viewer_file(app, view_idx);
        }
        AttachTarget::Post { no } => {
            suspend_modal(app);
            open_post_modal(app, no);
        }
    }
}

/// A post of the open thread by its number (`None` when not loaded here).
fn find_thread_post(app: &App, no: u64) -> Option<Post> {
    app.thread
        .as_ref()?
        .posts
        .iter()
        .find(|p| p.no == no)
        .cloned()
}

/// Show a quoted post in the post modal (starting a fresh chain).
fn open_post_modal(app: &mut App, no: u64) {
    let post = match find_thread_post(app, no) {
        Some(p) => p,
        None => {
            app.status = tr(app.lang, "пост не найден в этом треде").into();
            return;
        }
    };
    app.status = String::new();
    app.post_modal = Some(PostModal::new(no));
    for f in &post.files {
        let url = f.thumb.clone().unwrap_or_else(|| post_file_url(f));
        if !url.is_empty() {
            app.request_image(&url);
        }
    }
}

/// Follow a `>>no` from the post modal: show that post, keeping the chain so
/// Backspace/Esc steps back to the quoting one.
fn post_modal_follow(app: &mut App, no: u64) {
    let exists = app
        .thread
        .as_ref()
        .map(|t| t.posts.iter().any(|p| p.no == no))
        .unwrap_or(false);
    if !exists {
        app.status = tr(app.lang, "пост не найден в этом треде").into();
        return;
    }
    if let Some(m) = app.post_modal.as_mut() {
        if m.cur() == no {
            return;
        }
        m.path.push(no);
        m.reset_view();
    }
    app.status = String::new();
}

/// Backspace/Esc in the post modal: one step back in the chain, or close.
fn post_modal_back(app: &mut App) {
    if let Some(m) = app.post_modal.as_mut() {
        if m.path.len() > 1 {
            m.path.pop();
            m.reset_view();
            return;
        }
    }
    if app.post_modal.is_some() {
        app.post_modal = None;
        restore_past(app);
    }
}

/// Enter in the post modal: show the post's attachment list (files and
/// `>>no` replies, the same picker as from the thread) with the highlighted
/// entry pre-selected, keeping the post modal underneath; a post with a
/// single entry opens it at once.
fn open_post_modal_entry(app: &mut App) {
    let (no, idx) = match app.post_modal.as_ref() {
        Some(m) => (m.cur(), m.idx),
        None => return,
    };
    let post = match find_thread_post(app, no) {
        Some(p) => p,
        None => return,
    };
    open_entries_picker(app, &post, idx, true);
}

/// Link to the open thread, or to the thread selected in the catalog.
fn current_thread_link(app: &App) -> Option<String> {
    let scfg = app.cfg.site_cfg(&app.site)?;
    if let Some(t) = &app.thread {
        return Some(sites::thread_url(scfg, &t.board, t.no, t.archived));
    }
    if let (Some(board), Some(t)) = (&app.board, app.catalog.get(app.cat_idx)) {
        return Some(sites::thread_url(scfg, board, t.no, t.archived));
    }
    None
}

/// Direct link to one post of the open thread.
fn current_post_link(app: &App, no: u64) -> Option<String> {
    let scfg = app.cfg.site_cfg(&app.site)?;
    let t = app.thread.as_ref()?;
    Some(sites::post_url(scfg, &t.board, t.no, no, t.archived))
}

/// Put a link into the clipboard and report it in the status line.
fn copy_link(app: &mut App, url: String) {
    let lang = app.lang;
    match app.clipboard.set_clipboard_text(&url) {
        Ok(()) => app.status = tf(lang, "ссылка скопирована: {url}", &[("url", &url)]),
        Err(e) => {
            let es = e.to_string();
            app.status = tf(lang, "не удалось скопировать в буфер: {e}", &[("e", &es)]);
        }
    }
}

/// `y` outside the modals: copy the thread link (open thread or catalog row).
fn copy_thread_link(app: &mut App) {
    match current_thread_link(app) {
        Some(u) => copy_link(app, u),
        None => app.status = tr(app.lang, "нечего копировать: откройте тред или каталог").into(),
    }
}

/// `y` in the post modal: direct link to the post being shown.
fn copy_post_modal_link(app: &mut App) {
    let no = match app.post_modal.as_ref() {
        Some(m) => m.cur(),
        None => return,
    };
    match current_post_link(app, no) {
        Some(u) => copy_link(app, u),
        None => app.status = tr(app.lang, "нечего копировать: откройте тред или каталог").into(),
    }
}

fn open_selected(app: &mut App) {
    match app.focus {
        Focus::List => {
            if app.sites_view {
                if let Some(name) = app.site_names.get(app.site_idx).cloned() {
                    app.choose_site(name);
                }
            } else if app.board.is_none() {
                if let Some(b) = app.boards.get(app.board_idx) {
                    let uri = b.uri.clone();
                    app.board = Some(uri.clone());
                    app.catalog.clear();
                    app.cat_idx = 0;
                    app.list_scroll = 0.0;
                    app.thread = None;
                    app.tv = None;
                    app.request_catalog(&uri);
                }
            } else if let Some(t) = app.catalog.get(app.cat_idx) {
                let no = t.no;
                app.thread = None;
                app.tv = None;
                app.post_idx = 0;
                app.thread_scroll = 0.0;
                app.request_thread(no);
            }
        }
        Focus::Thread => open_post_attachments(app),
    }
}

fn go_back(app: &mut App) {
    match app.focus {
        Focus::Thread => {
            app.focus = Focus::List;
        }
        Focus::List => {
            if app.board.is_some() {
                app.board = None;
                app.catalog.clear();
                app.thread = None;
                app.tv = None;
                app.cat_idx = 0;
                app.list_scroll = 0.0;
                app.modal_past.clear();
            } else if !app.sites_view {
                app.sites_view = true;
                app.list_scroll = 0.0;
                app.site_idx = app
                    .site_names
                    .iter()
                    .position(|n| n == &app.site)
                    .unwrap_or(0);
            }
        }
    }
}

fn refresh(app: &mut App) {
    if app.sites_view {
        return;
    }
    if app.focus == Focus::Thread {
        if let Some(t) = &app.thread {
            let no = t.no;
            app.request_thread(no);
        }
    } else if let Some(b) = app.board.clone() {
        app.request_catalog(&b);
    } else {
        app.request_boards();
    }
}

/// Open the theme dropdown; remembers the theme to restore on Esc.
fn open_theme_picker(app: &mut App) {
    app.theme_picker = true;
    app.theme_pick_last = usize::MAX;
    app.theme_pick_orig = app.theme_idx;
    let cur = theme::index_of(&app.cfg.theme);
    app.theme_pick_idx = cur;
    if app.theme_idx != cur {
        app.theme_idx = cur;
        app.tv_dirty = true;
    }
    app.theme_pick_scroll = (cur as f32 * THEME_ROW_H - 140.0).max(0.0);
    app.editing = None;
}

fn picker_preview(app: &mut App, idx: usize) {
    let n = theme::THEMES.len();
    let i = idx.min(n.saturating_sub(1));
    if app.theme_pick_idx != i || app.theme_idx != i {
        app.theme_pick_idx = i;
        app.theme_idx = i;
        app.tv_dirty = true;
    }
}

fn close_theme_picker(app: &mut App, apply: bool) {
    if apply {
        app.theme_idx = app.theme_pick_idx;
        app.cfg.theme = theme::THEMES[app.theme_idx].name.to_string();
        app.cfg.save();
        app.status = tf(app.lang, "тема: {name}", &[("name", &app.cfg.theme)]);
    } else {
        app.theme_idx = app.theme_pick_orig;
        app.status = tr(app.lang, "тема: без изменений").into();
    }
    app.theme_picker = false;
    app.tv_dirty = true;
}

const FONT_ROW_H: f32 = 38.0;
/// Sample text for the font list, in the current UI language.
fn font_sample(lang: Lang) -> &'static str {
    tr(lang, "Съешь ещё этих мягких булок 0123456789 >>123")
}

fn open_font_picker(app: &mut App) {
    // rebuild the list from fontconfig each time, so newly installed fonts show up
    app.fonts_list = scan_fonts();
    app.font_picker = true;
    app.font_pick_last = usize::MAX;
    app.font_pick_orig = app.cfg.font.clone();
    let cur = app
        .fonts_list
        .iter()
        .position(|(_, p)| *p == app.cfg.font)
        .unwrap_or(0);
    app.font_pick_idx = cur;
    app.font_pick_scroll = (cur as f32 * FONT_ROW_H - 120.0).max(0.0);
    app.editing = None;
}

fn font_picker_preview(app: &mut App, idx: usize) {
    let n = app.fonts_list.len();
    if n == 0 {
        return;
    }
    let i = idx.min(n - 1);
    if app.font_pick_idx != i {
        app.font_pick_idx = i;
        app.cfg.font = app.fonts_list[i].1.clone();
        app.tv_dirty = true;
    }
}

fn close_font_picker(app: &mut App, apply: bool) {
    if apply {
        let i = app
            .font_pick_idx
            .min(app.fonts_list.len().saturating_sub(1));
        if let Some((name, path)) = app.fonts_list.get(i) {
            app.cfg.font = path.clone();
            app.cfg.save();
            app.status = tf(app.lang, "шрифт: {name}", &[("name", name)]);
        }
    } else {
        app.cfg.font = app.font_pick_orig.clone();
        app.status = tr(app.lang, "шрифт: без изменений").into();
    }
    app.font_picker = false;
    app.tv_dirty = true;
}

const LANG_ROW_H: f32 = 34.0;

/// Open the language dropdown; remembers the language to restore on Esc.
fn open_lang_picker(app: &mut App) {
    app.lang_picker = true;
    app.lang_pick_orig = app.lang;
    app.lang_pick_idx = app.lang.index();
    app.editing = None;
}

fn lang_picker_preview(app: &mut App, idx: usize) {
    let n = i18n::LANGS.len();
    if n == 0 {
        return;
    }
    let i = idx.min(n - 1);
    let l = Lang::from_index(i);
    if app.lang_pick_idx != i || app.lang != l {
        app.lang_pick_idx = i;
        app.lang = l;
        app.tv_dirty = true;
    }
}

fn close_lang_picker(app: &mut App, apply: bool) {
    if apply {
        app.cfg.lang = app.lang.code().to_string();
        app.cfg.save();
        let name = app.lang.native().to_string();
        app.status = tf(app.lang, "язык: {name}", &[("name", &name)]);
    } else {
        app.lang = app.lang_pick_orig;
        app.status = tr(app.lang, "язык: без изменений").into();
    }
    app.lang_picker = false;
    app.tv_dirty = true;
}

fn hit(rects: &[(f32, f32, f32, f32, usize)], x: f32, y: f32) -> Option<usize> {
    for &(rx, ry, rw, rh, idx) in rects {
        if x >= rx && x < rx + rw && y >= ry && y < ry + rh {
            return Some(idx);
        }
    }
    None
}

fn handle_mouse_move(app: &mut App, x: f32, y: f32, moved: bool) {
    if app.compose_modal.is_some() {
        return;
    }
    app.mouse = Some((x, y));
    if !moved {
        return;
    }
    app.mouse_active = true;
    if app.post_modal.is_some() {
        if let Some(i) = app.post_modal.as_ref().and_then(|m| hit(&m.hits, x, y)) {
            if let Some(m) = app.post_modal.as_mut() {
                m.idx = i;
            }
        }
        return;
    }
    if app.save_modal.is_some() {
        if let Some(i) = app.save_modal.as_ref().and_then(|s| hit(&s.hits, x, y)) {
            if let Some(s) = app.save_modal.as_mut() {
                s.idx = i;
            }
        }
        return;
    }
    if app.attach.is_some() {
        let hit_row = app.attach.as_ref().and_then(|a| hit(&a.hits, x, y));
        if let Some(i) = hit_row {
            if let Some(a) = app.attach.as_mut() {
                a.idx = i;
            }
        }
        return;
    }
    if app.lang_picker {
        if let Some(i) = hit(&app.lang_picker_hits, x, y) {
            lang_picker_preview(app, i);
        }
        return;
    }
    if app.font_picker {
        if let Some(i) = hit(&app.font_picker_hits, x, y) {
            font_picker_preview(app, i);
        }
        return;
    }
    if app.theme_picker {
        if let Some(i) = hit(&app.theme_picker_hits, x, y) {
            picker_preview(app, i);
        }
    }
}

fn handle_mouse_click(app: &mut App, x: f32, y: f32) {
    if app.compose_modal.is_some() {
        return;
    }
    app.mouse = Some((x, y));
    app.mouse_active = true;
    if app.post_modal.is_some() {
        let ref_no = app.post_modal.as_ref().and_then(|m| {
            m.ref_hits
                .iter()
                .find(|(rx, ry, rw, rh, _)| x >= *rx && x < *rx + *rw && y >= *ry && y < *ry + *rh)
                .map(|h| h.4)
        });
        if let Some(no) = ref_no {
            post_modal_follow(app, no);
            return;
        }
        if let Some(i) = app.post_modal.as_ref().and_then(|m| hit(&m.hits, x, y)) {
            if let Some(m) = app.post_modal.as_mut() {
                m.idx = i;
            }
            open_post_modal_entry(app);
        }
        return;
    }
    if app.save_modal.is_some() {
        if let Some(i) = app.save_modal.as_ref().and_then(|s| hit(&s.hits, x, y)) {
            let here = matches!(
                app.save_modal.as_ref().and_then(|s| s.rows.get(i)),
                Some(SaveRow::Here)
            );
            if here {
                if let Some(m) = app.save_modal.take() {
                    let dest = m.dest(i);
                    save_current_image(app, &dest);
                }
            } else if let Some(s) = app.save_modal.as_mut() {
                s.idx = i;
                s.open(i);
            }
        }
        return;
    }
    if app.attach.is_some() {
        let hit_row = app.attach.as_ref().and_then(|a| hit(&a.hits, x, y));
        if let Some(i) = hit_row {
            open_attachment(app, i);
        }
        return;
    }
    if app.focus == Focus::Thread && app.thread.is_some() {
        // a `>>no` reference highlighted in the thread body
        let ref_no = app
            .ref_hits
            .iter()
            .find(|(rx, ry, rw, rh, _)| x >= *rx && x < *rx + *rw && y >= *ry && y < *ry + *rh)
            .map(|h| h.4);
        if let Some(no) = ref_no {
            open_post_modal(app, no);
            return;
        }
    }
    if app.lang_picker {
        if let Some(i) = hit(&app.lang_picker_hits, x, y) {
            lang_picker_preview(app, i);
            close_lang_picker(app, true);
        }
        return;
    }
    if app.font_picker {
        if let Some(i) = hit(&app.font_picker_hits, x, y) {
            font_picker_preview(app, i);
            close_font_picker(app, true);
        }
        return;
    }
    if app.theme_picker {
        if let Some(i) = hit(&app.theme_picker_hits, x, y) {
            picker_preview(app, i);
            close_theme_picker(app, true);
        }
        return;
    }
    if app.settings_open && app.editing.is_none() {
        if let Some(i) = hit(&app.set_hits, x, y) {
            let fields = settings_fields(app);
            if i >= fields.len() {
                return;
            }
            app.set_idx = i;
            match fields[i].0.as_str() {
                "theme" => open_theme_picker(app),
                "font" => open_font_picker(app),
                "lang" => open_lang_picker(app),
                "proxy_all" => {
                    app.cfg.proxy_all = !app.cfg.proxy_all;
                    app.cfg.save();
                    let v = on_off(app.cfg.proxy_all);
                    app.status = tf(app.lang, "proxy_all: {v}", &[("v", &v)]);
                }
                _ => {}
            }
        }
    }
}

fn handle_mouse_wheel(app: &mut App, dy: f32) {
    if app.compose_modal.is_some() {
        return;
    }
    if std::env::var("CHUD_DEBUG").is_ok() {
        eprintln!(
            "[wheel] dy={} settings={} picker={}",
            dy, app.settings_open, app.theme_picker
        );
    }
    if let Some(m) = app.post_modal.as_mut() {
        let step = (m.view_h * 0.25).max(20.0);
        m.scroll = (m.scroll - dy * step * 3.0).clamp(0.0, m.max_scroll);
        return;
    }
    if let Some(s) = app.save_modal.as_mut() {
        let row_h = (app.m_body + 12.0).max(26.0);
        s.scroll = (s.scroll - dy * row_h * 3.0).max(0.0);
        return;
    }
    if let Some(a) = app.attach.as_mut() {
        a.scroll = (a.scroll - dy * ATT_ROW_H * 3.0).max(0.0);
        return;
    }
    if app.font_picker {
        app.font_pick_scroll = (app.font_pick_scroll - dy * FONT_ROW_H * 3.0).max(0.0);
    } else if app.theme_picker {
        app.theme_pick_scroll = (app.theme_pick_scroll - dy * THEME_ROW_H * 3.0).max(0.0);
    } else if app.settings_open && app.editing.is_none() {
        app.settings_scroll = (app.settings_scroll - dy * 60.0).max(0.0);
    }
}

fn handle_edit_key(app: &mut App, k: Keycode) {
    match k {
        Keycode::Return => {
            if let Some(buf) = app.editing.take() {
                let v = buf.trim().to_string();
                let key = settings_fields(app)[app.set_idx].0.clone();
                apply_setting(app, &key, &v);
                app.cfg.save();
                if !app.status.starts_with("proxy_all:") {
                    app.status = tr(app.lang, "сохранено").into();
                }
            }
        }
        Keycode::Escape => {
            app.editing = None;
        }
        Keycode::Backspace => {
            if let Some(buf) = app.editing.as_mut() {
                buf.pop();
            }
        }
        _ => {}
    }
}

fn handle_cmd_key(app: &mut App, k: Keycode) {
    match k {
        Keycode::Return => {
            let line = app.cmdline.take().unwrap_or_default();
            exec_cmd(app, &line);
        }
        Keycode::Escape => app.cmdline = None,
        Keycode::Backspace => {
            if let Some(b) = app.cmdline.as_mut() {
                b.pop();
            }
        }
        _ => {}
    }
}

fn exec_cmd(app: &mut App, line: &str) {
    let mut it = line.split_whitespace();
    match it.next().unwrap_or("") {
        "q" | "q!" | "quit" => app.quit = true,
        "copy" => {
            if app.viewer.is_some() {
                copy_current_image(app);
            } else {
                app.status = tr(
                    app.lang,
                    "нечего копировать: откройте картинку (Enter/i в треде)",
                )
                .into();
            }
        }
        "save" => {
            if app.viewer.is_some() {
                open_save_modal(app);
            } else {
                app.status = tr(
                    app.lang,
                    "нечего сохранять: откройте картинку (Enter/i в треде)",
                )
                .into();
            }
        }
        "help" | "h" => {
            app.help_open = true;
            app.help_scroll = 0.0;
        }
        "theme" => {
            if let Some(name) = it.next() {
                app.cfg.theme = name.to_string();
                app.theme_idx = theme::index_of(name);
                app.cfg.save();
                app.tv_dirty = true;
            }
        }
        "set" => {
            let key = it.next().unwrap_or("");
            let val = it.collect::<Vec<_>>().join(" ");
            let known = [
                "site",
                "theme",
                "font",
                "lang",
                "proxy",
                "proxy_all",
                "proxy_sites",
                "firefox_profile",
                "ffprofile",
                "user_agent",
                "ua",
                "save_dir",
                "savedir",
                "player_cmd",
                "player",
            ];
            if known.contains(&key) {
                apply_setting(app, key, &val);
                app.cfg.save();
            } else {
                app.status = tf(
                    app.lang,
                    ":set {key} — неизвестный параметр (есть: {list})",
                    &[("key", key), ("list", &known.join(", "))],
                );
            }
        }
        _ => {
            app.status = tf(app.lang, "неизвестная команда: {line}", &[("line", &line)]);
        }
    }
}

#[cfg(test)]
mod save_modal_tests {
    use super::{SaveModal, SaveRow};
    use std::path::PathBuf;

    fn tmp(prefix: &str) -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("{}-{}-{}", prefix, std::process::id(), n));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn lists_only_folders_with_here_and_up() {
        let root = tmp("cr-save-modal");
        std::fs::create_dir(root.join("b")).unwrap();
        std::fs::create_dir(root.join("A")).unwrap();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        let m = SaveModal::new(root.clone());
        assert_eq!(m.idx, 0);
        assert_eq!(m.rows[0], SaveRow::Here);
        assert_eq!(m.rows[1], SaveRow::Up);
        // subfolders, sorted case-insensitively, the plain file is not listed
        assert_eq!(m.rows[2], SaveRow::Sub("A".into()));
        assert_eq!(m.rows[3], SaveRow::Sub("b".into()));
        assert_eq!(m.rows.len(), 4);
        // destination of each row
        assert_eq!(m.dest(0), root);
        assert_eq!(m.dest(1), root.parent().unwrap().to_path_buf());
        assert_eq!(m.dest(3), root.join("b"));
        // Space opens the folder, Backspace goes back up
        let mut m = m;
        assert!(m.open(3));
        assert_eq!(m.dir, root.join("b"));
        assert_eq!(m.rows[0], SaveRow::Here);
        assert!(!m.open(0));
        assert!(m.up());
        assert_eq!(m.dir, root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn root_has_no_up_row_and_missing_dir_is_empty() {
        let root = SaveModal::new(PathBuf::from("/"));
        assert_eq!(root.rows[0], SaveRow::Here);
        assert!(!root.rows.contains(&SaveRow::Up));
        let gone = SaveModal::new(PathBuf::from("/nonexistent-chud-dir-xyz/sub"));
        assert_eq!(gone.rows.len(), 2);
        assert_eq!(gone.rows[0], SaveRow::Here);
        assert_eq!(gone.rows[1], SaveRow::Up);
    }
}

#[cfg(test)]
mod compose_tests {
    use super::*;

    #[test]
    fn parse_strips_service_lines_signals_and_file_refs() {
        let raw = "#chud: help line\nHello, anon! file:///tmp/cat.png tail\n\nfile://localhost/tmp/a%20b.jpg\n:send\n";
        let p = parse_compose_raw(raw);
        assert_eq!(p.signal, Some(ComposeSignal::Send));
        assert_eq!(p.text, "Hello, anon! tail");
        assert_eq!(
            p.files,
            vec![
                std::path::PathBuf::from("/tmp/cat.png"),
                std::path::PathBuf::from("/tmp/a b.jpg")
            ]
        );
    }

    #[test]
    fn parse_cancel_and_empty_ref_only_lines() {
        let raw = "file:///tmp/only.png\n\nline\n:cancel\n";
        let p = parse_compose_raw(raw);
        assert_eq!(p.signal, Some(ComposeSignal::Cancel));
        assert_eq!(p.text, "line");
        assert_eq!(p.files, vec![std::path::PathBuf::from("/tmp/only.png")]);
    }

    #[test]
    fn parse_captcha_line_and_answers() {
        let raw = "text\n:captcha 3 5 -1 2\n:send\n";
        let p = parse_compose_raw(raw);
        assert_eq!(p.text, "text");
        assert_eq!(
            p.captcha,
            Some(vec![
                "3".to_string(),
                "5".to_string(),
                "-1".to_string(),
                "2".to_string()
            ])
        );
        let tok = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(matches!(
            parse_captcha_answer(Lang::En, &tok(&["3", "5", "-1", "2"]), 8),
            CaptchaAnswer::Missing
        ));
        match parse_captcha_answer(Lang::En, &tok(&["1", "2", "3", "4"]), 8) {
            CaptchaAnswer::Ready(v) => assert_eq!(v, vec![0, 1, 2, 3]),
            _ => panic!("expected ready"),
        }
        assert!(matches!(
            parse_captcha_answer(Lang::En, &tok(&["?", "2", "3", "4"]), 8),
            CaptchaAnswer::Invalid(_)
        ));
        assert!(matches!(
            parse_captcha_answer(Lang::En, &tok(&["9", "2", "3", "4"]), 8),
            CaptchaAnswer::Invalid(_)
        ));
        let tmpl = compose_template(Lang::En, true);
        assert!(tmpl.contains(":captcha ? ? ? ?"));
        assert!(tmpl.contains("-1"));
        let plain = compose_template(Lang::En, false);
        assert!(!plain.contains(":captcha"));
        assert!(plain.contains(":send"));
    }

    #[test]
    fn editor_argv_substitutes_or_appends_file() {
        let p = std::path::Path::new("/tmp/post.txt");
        let (prog, args) = editor_argv("nvim -u NONE {file}", p);
        assert_eq!(prog, "nvim");
        assert_eq!(args, vec!["-u", "NONE", "/tmp/post.txt"]);
        let (prog, args) = editor_argv("nvim", p);
        assert_eq!(prog, "nvim");
        assert_eq!(args, vec!["/tmp/post.txt"]);
    }
}

#[cfg(test)]
mod player_tests {
    use super::{player_argv, player_display};
    use std::path::Path;

    #[test]
    fn default_appends_file_and_strips_display_tail() {
        let (prog, args) = player_argv("", Path::new("/tmp/a.webm"), "a.webm");
        assert_eq!(prog, "mpv");
        assert_eq!(args, vec!["/tmp/a.webm".to_string()]);
        assert_eq!(player_display(""), "mpv");
        assert_eq!(
            player_display("  mpv --force-window=yes --keep-open=no  "),
            "mpv"
        );
        assert_eq!(player_display("vlc --fullscreen"), "vlc");
    }

    #[test]
    fn flags_and_placeholders_are_expanded() {
        let (prog, args) = player_argv(
            "vlc --fullscreen --title={name} {file}",
            Path::new("/cache/x.mp4"),
            "x.mp4",
        );
        assert_eq!(prog, "vlc");
        assert_eq!(
            args,
            vec![
                "--fullscreen".to_string(),
                "--title=x.mp4".to_string(),
                "/cache/x.mp4".to_string()
            ]
        );
        let (prog, args) = player_argv("mpv --fs", Path::new("/cache/y.webm"), "y.webm");
        assert_eq!(prog, "mpv");
        assert_eq!(args, vec!["--fs".to_string(), "/cache/y.webm".to_string()]);
    }
}
