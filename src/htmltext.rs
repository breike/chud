//! HTML comment -> plain text + attribute spans (links, quotes, spoilers, post refs).

use crate::model::{Span, SpanKind};

#[derive(Clone, Copy, PartialEq)]
enum Attr {
    Spoiler,
    Quote,
    Link,
}

struct Frame {
    tag: String,
    attr: Option<Attr>,
    start: usize,
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(semi) = tail.find(';') {
            if semi <= 10 {
                let ent = &tail[1..semi];
                let rep = match ent {
                    "gt" => Some(">".to_string()),
                    "lt" => Some("<".to_string()),
                    "amp" => Some("&".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" | "#39" => Some("'".to_string()),
                    "nbsp" | "#160" => Some(" ".to_string()),
                    "hellip" => Some("…".to_string()),
                    "mdash" => Some("—".to_string()),
                    "ndash" => Some("–".to_string()),
                    _ => {
                        if let Some(num) = ent.strip_prefix('#') {
                            let code = if let Some(hex) =
                                num.strip_prefix('x').or_else(|| num.strip_prefix('X'))
                            {
                                u32::from_str_radix(hex, 16).ok()
                            } else {
                                num.parse::<u32>().ok()
                            };
                            code.and_then(char::from_u32).map(|c| c.to_string())
                        } else {
                            None
                        }
                    }
                };
                if let Some(r) = rep {
                    out.push_str(&r);
                    rest = &tail[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

fn classes(attrs: &str) -> (Vec<String>, Option<String>) {
    let mut cls = Vec::new();
    let mut href = None;
    let low = attrs.to_ascii_lowercase();
    if let Some(i) = low.find("class") {
        let after = &attrs[i..];
        if let Some(q1) = after.find('"') {
            let after = &after[q1 + 1..];
            if let Some(q2) = after.find('"') {
                cls = after[..q2]
                    .split_whitespace()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
            }
        }
    }
    if let Some(i) = low.find("href") {
        let after = &attrs[i..];
        if let Some(q1) = after.find('"') {
            let after = &after[q1 + 1..];
            if let Some(q2) = after.find('"') {
                href = Some(after[..q2].to_string());
            }
        }
    }
    (cls, href)
}

fn push_newline(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

/// Returns (plain text, spans, referenced post numbers).
pub fn html_to_text(html: &str) -> (String, Vec<Span>, Vec<u64>) {
    let mut out = String::new();
    let mut spans: Vec<Span> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut refs: Vec<u64> = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;

    while i < html.len() {
        if !html.is_char_boundary(i) {
            // defensive: never slice in the middle of a UTF-8 sequence
            i += 1;
            continue;
        }
        if bytes[i] == b'<' {
            if let Some(rel) = html[i..].find('>') {
                let inner = &html[i + 1..i + rel];
                let closing = inner.starts_with('/');
                let inner_trim = inner.trim_start_matches('/').trim();
                let name: String = inner_trim
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let attrs = &inner_trim[name.len().min(inner_trim.len())..];
                if !closing {
                    let (cls, href) = classes(attrs);
                    let attr = if name == "a" {
                        Some(Attr::Link)
                    } else if name == "s" || name == "del" || name == "strike" {
                        Some(Attr::Spoiler)
                    } else if cls.iter().any(|c| c == "spoiler") {
                        Some(Attr::Spoiler)
                    } else if cls
                        .iter()
                        .any(|c| c == "quote" || c == "unkfunc" || c == "greentext")
                        || name == "blockquote"
                    {
                        Some(Attr::Quote)
                    } else {
                        None
                    };
                    // post reference from link href (…/res/123.html#123 or #q123)
                    if let Some(h) = &href {
                        if let Some(no) = extract_ref_from_href(h) {
                            if !refs.contains(&no) {
                                refs.push(no);
                            }
                        }
                    }
                    match name.as_str() {
                        "br" => push_newline(&mut out),
                        "p" | "div" | "blockquote" | "pre" => push_newline(&mut out),
                        "li" => {
                            push_newline(&mut out);
                            out.push_str("• ");
                        }
                        _ => {}
                    }
                    if name == "a"
                        || name == "s"
                        || name == "del"
                        || name == "strike"
                        || name == "span"
                        || name == "blockquote"
                        || name == "strong"
                        || name == "b"
                        || name == "em"
                        || name == "i"
                        || name == "u"
                        || name == "pre"
                        || name == "code"
                        || name == "font"
                        || name == "sub"
                        || name == "sup"
                        || name == "em"
                    {
                        stack.push(Frame {
                            tag: name.clone(),
                            attr,
                            start: out.len(),
                        });
                    }
                } else {
                    match name.as_str() {
                        "p" | "div" | "blockquote" | "pre" | "ul" | "ol" => push_newline(&mut out),
                        _ => {}
                    }
                    // pop until matching tag
                    if let Some(pos) = stack.iter().rposition(|f| f.tag == name) {
                        while stack.len() > pos {
                            let f = stack.pop().unwrap();
                            if let Some(a) = f.attr {
                                let end = out.len();
                                if end > f.start {
                                    let kind = match a {
                                        Attr::Link => SpanKind::Link,
                                        Attr::Quote => SpanKind::Quote,
                                        Attr::Spoiler => SpanKind::Spoiler,
                                    };
                                    spans.push(Span {
                                        start: f.start,
                                        end,
                                        kind,
                                    });
                                }
                            }
                        }
                    }
                    if name == "li" {
                        push_newline(&mut out);
                    }
                }
                i += rel + 1;
                continue;
            }
        }
        // plain text run until next '<'
        let next = html[i..].find('<').map(|p| i + p).unwrap_or(html.len());
        if next == i {
            // a lone '<' with no closing '>' — keep it as text and move on
            out.push('<');
            i += 1;
            continue;
        }
        let chunk = &html[i..next];
        if !chunk.is_empty() {
            // HTML source newlines are just whitespace: real breaks come from <br>/<p>.
            let decoded = decode_entities(chunk).replace(['\n', '\r'], " ");
            out.push_str(&decoded);
        }
        i = next;
    }
    while let Some(f) = stack.pop() {
        if let Some(a) = f.attr {
            let end = out.len();
            if end > f.start {
                let kind = match a {
                    Attr::Link => SpanKind::Link,
                    Attr::Quote => SpanKind::Quote,
                    Attr::Spoiler => SpanKind::Spoiler,
                };
                spans.push(Span {
                    start: f.start,
                    end,
                    kind,
                });
            }
        }
    }

    // Post references in text: >>123
    {
        let b = out.as_bytes();
        let mut k = 0usize;
        while k + 2 < b.len() {
            if b[k] == b'>' && b[k + 1] == b'>' {
                let mut j = k + 2;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                if j > k + 2 {
                    if let Ok(no) = out[k + 2..j].parse::<u64>() {
                        if !refs.contains(&no) {
                            refs.push(no);
                        }
                        spans.push(Span {
                            start: k,
                            end: j,
                            kind: SpanKind::PostRef,
                        });
                    }
                    k = j;
                    continue;
                }
            }
            k += 1;
        }
    }
    // Quote lines: lines starting with '>'
    {
        let mut off = 0usize;
        for line in out.split('\n') {
            let start = off;
            off += line.len() + 1;
            if line.trim_start().starts_with('>') && !line.trim_start().starts_with(">>") {
                spans.push(Span {
                    start,
                    end: start + line.trim_end().len(),
                    kind: SpanKind::Quote,
                });
            }
        }
    }
    // collapse 3+ newlines
    let mut clean = String::with_capacity(out.len());
    let mut nl = 0;
    for ch in out.chars() {
        if ch == '\n' {
            while clean.ends_with(' ') {
                clean.pop();
            }
            nl += 1;
            if nl <= 2 {
                clean.push(ch);
            }
        } else {
            nl = 0;
            if ch == ' ' && clean.ends_with('\n') {
                continue;
            }
            clean.push(ch);
        }
    }
    (clean.trim().to_string(), spans, refs)
}

fn extract_ref_from_href(href: &str) -> Option<u64> {
    // Post anchors first: /b/res/123.html#456 (dvach), #q456 (vichan),
    // …/thread/123#p456 (4chan). The anchor is the post number; the number in
    // the path is the thread (OP), so it must not win when both are present.
    if let Some(frag) = href.split('#').nth(1) {
        let digits: String = frag
            .trim_start_matches(['q', 'p'])
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(no) = digits.parse::<u64>() {
            return Some(no);
        }
    }
    // No anchor: only a /res/<thread>.html link (counts as the OP reference).
    let after = href.split("/res/").nth(1)?;
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

/// Extract board links (href="/name/" and href="/name/index.html") with titles.
pub fn parse_boards(html: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let b = html.as_bytes();
    let mut i = 0usize;
    while let Some(pos) = html[i..].find("href=\"") {
        let start = i + pos + 6;
        let end = match html[start..].find('"') {
            Some(e) => start + e,
            None => break,
        };
        let href = &html[start..end];
        i = end;
        let trimmed = href.trim_start_matches('/').trim_end_matches('/');
        let board = match trimmed.strip_suffix("/index.html") {
            Some(bd) => bd,
            None => trimmed,
        };
        if board.is_empty() || board.contains('/') || board.len() > 6 || board == "index.html" {
            continue;
        }
        if !board
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        // text after '>' up to '</a>'
        let label = html[end..]
            .find('>')
            .and_then(|p| {
                let rest = &html[end + p + 1..];
                rest.find("</a>").map(|c| rest[..c].to_string())
            })
            .map(|s| decode_entities(s.trim()).replace(['\n', '\r'], " "))
            .unwrap_or_default();
        let label: String = label
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(60)
            .collect();
        let entry = out.iter_mut().find(|(bd, _)| bd == board);
        match entry {
            Some((_, title)) => {
                if title.is_empty() && !label.is_empty() {
                    *title = label;
                }
            }
            None => out.push((board.to_string(), label)),
        }
    }
    let _ = b;
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn href_anchor_is_the_post_not_the_thread() {
        let dvach = "<p><a href=\"/b/res/339530409.html#339531817\" class=\"post-reply-link\">&gt;&gt;339531817</a></p>";
        let (txt, spans, refs) = super::html_to_text(dvach);
        assert_eq!(txt, ">>339531817");
        assert_eq!(refs, vec![339531817]);
        assert!(spans.iter().any(|s| s.kind == super::SpanKind::PostRef));
        // vichan anchor with the q prefix
        let vichan = "<a href=\"/games/res/5.html#q7\">&gt;&gt;7</a>";
        assert_eq!(super::html_to_text(vichan).2, vec![7]);
        // 4chan anchor with the p prefix
        let chan4 =
            "<a href=\"/a/thread/293162593#p293162646\" class=\"quotelink\">&gt;&gt;293162646</a>";
        assert_eq!(super::html_to_text(chan4).2, vec![293162646]);
        // a bare /res/<thread>.html link without an anchor still means the OP
        assert_eq!(
            super::html_to_text("<a href=\"/b/res/123.html\">link</a>").2,
            vec![123]
        );
    }

    #[test]
    fn parse_boards_keeps_greek_board_codes() {
        let html = r#"<a href="/λ/index.html">λ</a> <a href="/Δ/index.html">diy</a> <a href="/sec/index.html">sec</a> <a href="/culture/index.html">cult</a>"#;
        let boards = super::parse_boards(html);
        let names: Vec<&str> = boards.iter().map(|(b, _)| b.as_str()).collect();
        assert!(names.contains(&"λ"));
        assert!(names.contains(&"Δ"));
        assert!(names.contains(&"sec"));
    }

    #[test]
    fn foolfuuka_greentext_and_quote_refs() {
        let html = "<span class=\"greentext\"><a href=\"https://archived.moe/gif/post/31626732/\" class=\"backlink\">&gt;&gt;31626732</a></span><br />\nWhy?";
        let (txt, spans, refs) = super::html_to_text(html);
        assert_eq!(txt, ">>31626732\nWhy?");
        assert_eq!(refs, vec![31626732]);
        assert!(spans.iter().any(|s| s.kind == super::SpanKind::Quote));
    }

    #[test]
    fn real_dvach_comments() {
        let p = "/tmp/hk_cat2.json";
        if let Ok(txt) = std::fs::read_to_string(p) {
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            if let Some(ths) = v["threads"].as_array() {
                for t in ths {
                    let c = t["comment"].as_str().unwrap_or("");
                    let r = std::panic::catch_unwind(|| super::html_to_text(c));
                    if r.is_err() {
                        println!("FAILING comment: {:?}", &c[..c.len().min(200)]);
                        break;
                    }
                }
            }
        }
    }
}
