//! Normalized data model shared by all site adapters.

#[derive(Clone, Debug, Default)]
pub struct Board {
    pub uri: String,
    pub title: String,
    pub category: String,
}

#[derive(Clone, Debug, Default)]
pub struct FileRef {
    pub src: String,
    pub thumb: Option<String>,
    pub name: String,
    pub size: u64,
    pub w: u32,
    pub h: u32,
    pub spoiler: bool,
    pub mime: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpanKind {
    Link,
    Quote,
    Spoiler,
    PostRef,
}

#[derive(Clone, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
}

#[derive(Clone, Debug, Default)]
pub struct Post {
    pub no: u64,
    pub name: String,
    pub subject: Option<String>,
    pub date: String,
    pub text: String,
    pub spans: Vec<Span>,
    /// Post numbers referenced by `>>123` in the body.
    pub refs: Vec<u64>,
    pub files: Vec<FileRef>,
    pub op: bool,
    pub capcode: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Thread {
    pub no: u64,
    pub board: String,
    pub subject: String,
    pub posts: Vec<Post>,
    pub replies: u32,
    pub images: u32,
    pub sticky: bool,
    /// true when the thread came from the FoolFuuka archive fallback
    /// (closed 4chan boards): its web links point at the archive, not 4chan.
    pub archived: bool,
}

impl Thread {
    pub fn title(&self) -> String {
        if !self.subject.is_empty() {
            crate::htmltext::decode_entities(&self.subject)
        } else {
            self.posts
                .first()
                .map(|p| {
                    p.text
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(70)
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
    }
}

/// Convert unix seconds to "YYYY-MM-DD HH:MM" (UTC).
pub fn fmt_unix(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let days = ts.div_euclid(86400);
    let rem = ts.rem_euclid(86400);
    let (h, mi) = (rem / 3600, (rem % 3600) / 60);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, h, mi)
}

/// "2026-12-25T07:09:25.244Z" -> "2026-12-25 07:09"
pub fn fmt_iso(s: &str) -> String {
    if s.len() >= 16 && s.as_bytes()[4] == b'-' {
        format!("{} {}", &s[0..10], &s[11..16])
    } else {
        s.chars().take(16).collect()
    }
}
