# chud — imageboard reader in Rust + SDL3

A reader for 4chan, dvach (makaba) and vichan instances (lainchan, leftypol,
endchan, kohlchan) with vim controls, an adaptive layout, configurable proxy,
cookie import from a Firefox profile, colour palettes, a fontconfig-driven font
picker and a six-language UI.

## 1. Stack and verified facts

| what | version / fact |
|---|---|
| Rust | 1.101.0 (Arch) |
| SDL3 | 3.4.22 + sdl3_ttf 3.2.2 + sdl3_image 3.4.10 |
| `sdl3` crate | `=0.24.0`, features `["ttf","image","unsafe_textures"]` (no gfx — not ported) |
| HTTP | `ureq 3.6.1`, features `["json","socks-proxy","rustls"]`; `Proxy::new("socks5h://…")` supported |
| SQLite (Firefox cookies) | `rusqlite 0.44` with `bundled` |
| JSON | `serde` + `serde_json` |
| images | `image 0.25` (png/jpeg/webp/gif), used to re-encode for the clipboard |

Site endpoints (verified live from this machine):

* **4chan** — `a.4cdn.org` (needs the proxy: a direct answer is truncated).
  `/boards.json` lists 77 boards (2027-01); 71 answer, while six closed NSFW
  boards (gif, hc, hm, r, s, soc) still appear in the list but answer 404 there,
  so catalog/thread fall back to `archived.moe`
  (`/_/api/chan/index/?board=&page=` and `/_/api/chan/thread/?board=&num=`),
  which needs the `cf_clearance` cookie from the Firefox profile, the Firefox UA
  and Tor. The archive usually stores only previews, so `media_link: null` falls
  back to `thumb_link` (the remote link is an HTML redirect to the dead
  i.4cdn.org), and `span.greentext` counts as a quote.
  `i.4cdn.org` for images (429 is a per-Tor-exit rate limit, handled by retry).
  `/boards.json`, `/{board}/catalog.json` (array of pages),
  `/{board}/thread/{no}.json` (`{posts:[]}`).
  File fields sit inline in the post (`tim`, `ext`, `filename`, `fsize`, `w`, `h`,
  `tn_w`, `tn_h`, `md5`); thumb `https://i.4cdn.org/{board}/{tim}s.jpg`,
  src `https://i.4cdn.org/{board}/{tim}{ext}`.
* **dvach (makaba)** — `2ch.su` (or `2ch.org`) directly; `/api/mobile/v2/boards`
  (plus the hardcoded `/test/` board, which that API omits),
  `/{board}/catalog.json` (`threads[]`), `/{board}/index.json`,
  `/{board}/res/{no}.json` (`threads[0].posts[]`). Files:
  `files[{name,path,thumbnail,size,type,width,height,md5,duration}]` with relative
  `path`/`thumbnail` (`/b/src/...`); media may redirect between mirrors (redirects
  are followed). `comment` is HTML. `date` is a display string, `timestamp` is unix.
* **vichan A (lainchan)** — `/{board}/catalog.json` (pages `{page,threads[]}`),
  `/{board}/res/{no}.json` (`{posts[]}`). Files inline (`tim`, `ext`, …) or a
  `files[]` array; multi-file posts carry the first file inline and the rest in
  `extra_files`; thumbs `/{board}/thumb/{tim}.png`,
  src `/{board}/src/{tim}{ext}`. Board codes may be Greek (`λ`, `Δ`, `Ω`), so
  board path segments are percent-encoded when building catalog/thread/image
  URLs (`enc_board`, preserving already-encoded CLI link segments). The
  `/test/` board exists but is not linked from the front page, so it is added
  to the lainchan board list by hand (`with_lainchan_test`).
* **vichan A+ (leftypol)** — same JSON, but files come in `files[]` with ready
  `file_path` / `thumb_path` (webp) and `extra_files`; **needs `cf_clearance` from
  Firefox + the Firefox UA + the Tor proxy** (otherwise a Cloudflare 403 challenge).
  Boards: `/420/ /AKM/ /alt/ /anime/ /draw/ /edu/ /games/ /hobby/ /labor/ /latam/ …`
  (scraped from the HTML index).
* **vichan B (endchan, kohlchan)** — `/{board}/catalog.json` is a **flat array**
  `{threadId,postCount,fileCount,subject,message,thumb,files[]}`;
  `/{board}/res/{id}.json` → `{posts:[{postId,id?,name,subject,message,creation(ISO),
  files[{originalName,path,thumb,mime,size,width,height}],markdown,flag…}]}`.
  Reachable through Tor.
* **soyjak.st** — returns truncated JSON (~19 KB), not supported.

## 2. Project layout

```
chud/
  Cargo.toml
  README.md
  PLAN.md
  AGENTS.md    — rules for code changes (docs must follow code, conventions, checks)
  src/
    main.rs      — event loop, App state, vim keys, rendering
    config.rs    — Config (proxy, Firefox profile, theme, font, lang, sites) + load/save
    i18n.rs      — translations (en/ru/de/es/fr/zh), keyed by the Russian source string
    theme.rs     — colour palettes + WCAG contrast correction
    cookies.rs   — Firefox cookies.sqlite import and persistent cookie jar
    http.rs      — ureq client with proxy, cookie jar, POST/multipart, UA, retries
    posting.rs   — posting backends: dvach emoji captcha/PoW, lainchan anti-bot form
    model.rs     — normalised Board / Thread / Post / FileRef / Span
    sites.rs     — Site trait and 4chan / dvach / vichan A / vichan B adapters
                   + FoolFuuka archive fallback (archived.moe) for closed boards
                   + web link builders (thread_url/post_url) and parse_link
    htmltext.rs  — comment HTML → flat text + ranges (links, quotes, spoilers)
    net.rs       — background worker: request queue (boards/catalog/thread/image/captcha/post) → events
  docs/
    themes.gif   — README recording: a random 4chan /a/ thread in all 49 colour themes, 1 s per frame
```

## 3. Config

`~/.config/chud/config.json` (all fields have serde defaults; a partial or
hand-written file loads, unknown fields are ignored; on first start a file left
at the pre-rename path `~/.config/chanreader/config.json` is copied over once):

```json
{
  "site": "dvach",
  "theme": "catppuccin",
  "lang": "en",
  "proxy": "",
  "proxy_all": false,
  "proxy_sites": ["4chan", "leftypol", "endchan", "kohlchan"],
  "firefox_profile": "/home/rusty/.mozilla/firefox/ktlk853h.Default User",
  "user_agent": "Mozilla/5.0 (X11; Linux x86_64; rv:162.0) Gecko/20100101 Firefox/162.0",
  "font": "",
  "save_dir": "/home/rusty/Pictures/chud",
  "player_cmd/editor_cmd": "mpv",
  "sites": {
    "4chan":    {"base": "https://a.4cdn.org", "cdn": "https://i.4cdn.org", "kind": "chan4"},
    "dvach":    {"base": "https://2ch.su", "kind": "dvach", "boards_url": "/api/mobile/v2/boards"},
    "lainchan": {"base": "https://lainchan.org", "kind": "vichan_a"},
    "leftypol": {"base": "https://leftypol.org", "kind": "vichan_a", "need_proxy": true, "need_cookie": true},
    "endchan":  {"base": "https://endchan.org", "kind": "vichan_b", "need_proxy": true},
    "kohlchan": {"base": "https://kohlchan.net", "kind": "vichan_b", "need_proxy": true}
  }
}
```

Proxy rules (`Config::use_proxy`): nothing is proxied when `proxy` is empty; with
`proxy_all` everything is; otherwise a site is proxied when its `need_proxy` flag is
true or its name is listed in `proxy_sites`. The Firefox profile is read only for
requests to the site's host (all cookies whose domain is a suffix of the host,
expired ones dropped) as a fallback seed; cookies received from sites are kept in
`~/.config/chud/cookies.json` (`Config::cookies_path`). `firefox_profile` is
auto-detected by scanning `~/.mozilla/firefox` for `cookies.sqlite`, and
`user_agent` from that profile's `compatibility.ini` (`LastVersion`/`Version`
major). On a parse error the broken file is copied to
`config.json.bak-<unix secs>` and the structured issue is surfaced in the status
line (translated). Saves go through `atomic_write` (unique temp file in the same
directory, `sync_all`, `rename`), so a concurrently running second chud window
never reads a half-written JSON file.

## 4. Model

```rust
struct Board { uri: String, title: String, category: String }
struct FileRef { src: String, thumb: Option<String>, name: String, size: u64,
                 w: u32, h: u32, spoiler: bool, mime: String }
struct Post { no: u64, name: String, subject: Option<String>, date: String,
              text: String, spans: Vec<Span>, files: Vec<FileRef>,
              refs: Vec<u64>, op: bool, capcode: Option<String> }
struct Span { start: usize, end: usize, kind: SpanKind }  // Link, Quote, Spoiler, PostRef
struct Thread { no: u64, board: String, subject: String, posts: Vec<Post>,
                replies: u32, images: u32, sticky: bool, archived: bool }
```

`Post.text` is flat UTF-8; `spans` are byte ranges for highlighting/clicking
(`PostRef` spans drive the highlighted, clickable `>>no` runs in the thread and the
post modal). `Post.refs` holds the distinct referenced post numbers; `Span`
`PostRef` spans come from `>>123` in the text, hrefs contribute through their
anchor first (`#456`, `#q456`, `#p456`; only a bare `/res/<thread>.html` without
an anchor counts as the OP), so a quote in a dvach/vichan thread does not add the
thread number to the reply list. `Thread.archived` is true for threads fetched
from the FoolFuuka fallback: `sites::thread_url` / `sites::post_url` build the
canonical web links used by `y` (chan4 web host `boards.4chan.org`, archive
`/{board}/thread/{no}/` and `/{board}/post/{no}/`, dvach `…/res/{no}.html#{post}`,
vichan `…/res/{no}.html#q{post}`).

## 5. Network layer

* `http.rs`: `Client { agent, jar: Arc<Mutex<Jar>>, jar_path, had_cookie }`.
  * `Client::new(proxy, ua, jar, jar_path)` — `ureq::Proxy::new` when proxied, UA
    only when non-empty, `http_status_as_error(false)`, timeout 30 s. Every request
    derives its `Cookie:` header from the jar for that URL; every response's
    `Set-Cookie` is stored and, for persistent entries, written to
    `~/.config/chud/cookies.json`.
  * `get_text(url)` / `get_bytes(url)`: retries on 403/429/5xx (4 attempts, delays
    0/400/1200/2500 ms), up to 32 MiB per body.
  * `post_json(url, body)` and `post_multipart(url, fields, file_field, files,
    headers)`: single attempt (stateful), absorb response cookies.
* `cookies.rs`: imports a Firefox profile's `cookies.sqlite` (copy + `-wal`/`-shm`
  into a pid-keyed temp dir, `SELECT host,name,value,expiry FROM moz_cookies`,
  skip expired, suffix-match the host) as non-persisted fallback entries; `Jar`
  stores received cookies (domain/path/expiry/Secure, Max-Age and Expires parsed),
  matches URLs, overwrites by name+domain+path and persists only site-received
  cookies (`persist: true`) with `atomic_write` (temp file + rename). Never
  fails hard.
* `net.rs`: `Cmd::{Boards,Catalog,Thread,Image,File,CaptchaStart,Post}` and
  `Ev::{Boards,Catalog,Thread,Image,FileProgress,FileReady,Captcha,Posted}`; a
  dispatcher thread re-reads `Config::load()` per command and spawns a thread per
  command so blocking downloads/posting never stall catalog loads. The UI never
  blocks.
* `posting.rs`: site posting backends. dvach: `start_captcha` calls
  `/api/captcha/emoji/id` then `/api/captcha/emoji/show?id=`, decodes the PNGs
  with `base64` (icon base64 strings double as stable identities); `post_dvach`
  clicks the selected icons via `/api/captcha/emoji/click`, follows the
  re-randomised keyboards by matching icon identities, solves
  `sha512(template.replace("%d", i)) == hash` with `sha2`, then POSTs multipart
  fields (`task=post`, board, thread, comment, `emoji_captcha_id`,
  `2ch_challenge`, `file[]` attachments) to `/user/posting?nc=1`. A vanished
  target or server captcha error becomes `PostOutcome::CaptchaRetry`, other
  error codes become `PostOutcome::Failed`; success returns the post/thread
  number. Response cookies (`usercode_auth`, `op_<board>_<thread>`) stay in the
  jar. lainchan (vichan): `post_lainchan` fetches the board/thread HTML right
  before posting, parses every `input`/`textarea` of `<form name="post">`
  (including the emoji-named hidden anti-bot fields and `hash`, decoded from
  HTML entities), overwrites board/thread/name/email/subject/body/password,
  POSTs multipart to `/post.php` with `file1`…`file3` (`post_multipart_named`)
  and parses the new post/thread from the **unfollowed** 302 `Location`
  (ureq drops URL fragments on redirects, vichan puts the post number there).

## 6. Adapters (sites.rs)

### Opening links (`chud <link>`)

`sites::parse_link(cfg, raw) -> Option<ThreadLink>` maps a web link back to
`{site, board, thread, post}` using the configured sites: the host is matched
against each site's `base`/`cdn` host, then against the site's `archive_base`
(archive links), then against built-in aliases (`boards.4chan.org` /
`boards.4channel.org` / `*.4cdn.org` → a `chan4` site; `2ch.su` / `2ch.org` → a
`dvach` site; `archived.moe` → the `chan4` site). Path patterns:
`/{board}/thread/{n}`, `/{board}/res/{n}.html` and, on an archive host,
`/{board}/post/{p}/`. The fragment (`#123`, `#q123`, `#p123`) is the post
anchor. An archive post permalink yields `thread == 0` and the post number in
`post`: `Chan4::thread` requests the live thread with that number, gets a 404,
tries the archive thread API, and if that has no such OP asks the archive
`/_/api/chan/post/?board=…&num=…` for `thread_num` (0 for an OP means the post
is the thread) and fetches that thread. `main()` loads the config once, parses
the first argument (exit 2 with a usage line when it is not a link) and passes
`Option<ThreadLink>` to `run_gui`, where `App::open_link` switches site, sets
`board`, requests the catalog and the thread, and remembers the post in
`pending_post`; the `Ev::Thread` handler selects it (`post_idx`) so the usual
selection scrolling brings it into view.

```rust
trait Site {
    fn id(&self) -> &str;
    fn boards(&self, http: &Client) -> Result<Vec<Board>>;
    fn catalog(&self, http: &Client, board: &str) -> Result<Vec<Thread>>;
    fn thread(&self, http: &Client, board: &str, no: u64) -> Result<Thread>;
}
```

JSON is parsed through `serde_json::Value` (no rigid structs: most fields are
optional). Date normalisation: unix → `YYYY-MM-DD HH:MM`; ISO (`creation`) → cut
to minutes.

| adapter | catalog | thread | files |
|---|---|---|---|
| `chan4` | array of pages → `threads[]` | `{posts:[]}`, OP `resto=0` | inline fields → `i.4cdn.org` |
| `dvach` | `{threads:[]}` | `{threads:[{posts:[]}]}` | `files[]` → site base (`2ch.su`/`2ch.org`) + `path`/`thumbnail` |
| `vichan_a` | array of pages → `threads[]` | `{posts:[]}` | inline `tim`→`thumb/{tim}.png`/`src/{tim}{ext}` (+ `extra_files`); else `files[]` with `file_path`/`thumb_path` |
| `vichan_b` | flat array with `threadId` | `{posts:[{postId,message,creation,files[]}]}` | `files[]` → `base + path` / `base + thumb` |

## 7. HTML → text (htmltext.rs)

Tags handled: `br`, `p`, `b/strong`, `i/em`, `u`, `s/del/strike` (spoiler),
`pre/code`, `a[href]`, `span[class]` (`spoiler`, `quote`, `unkfunc`), `ul/li`,
`blockquote`, `div`. Entities: `&gt; &lt; &amp; &quot; &#39; &nbsp; &hellip;` plus
numeric ones. Rules:

* `<br>`/`</p>`/`</li>` → newline, `li` → "• ";
* text inside `span.spoiler`, `s`, `del` → `SpanKind::Spoiler`;
* `>>123` in the text and `<a href="…/res/123…">` → `SpanKind::PostRef` + `refs`;
* `a[href]` (http…) → `SpanKind::Link`;
* lines starting with `>` → `SpanKind::Quote`.

The scanner always makes forward progress (an unterminated `<` was a real hang)
and never slices through a UTF-8 char boundary (Cyrillic text used to panic).

## 8. UI (main.rs)

### Modes
* **Sites** — the site list (first screen): name, host, adapter kind, proxy and
  Firefox-cookie tags.
* **Boards** — board list of the chosen site.
* **Catalog** — thread list with the OP thumbnail, title, meta and a preview.
* **Thread** — posts top to bottom; visible posts request missing thumbnails
  lazily (so long threads are not capped by the initial prefetch); each post renders the thumbnails of all its
  files as a wrapped grid (cell 150 px high, aspect-based width, placeholders while
  loading).
* **Settings** — form: site, theme, font, lang, proxy, proxy_all, proxy_sites,
  firefox_profile, user_agent, save_dir, player_cmd, with per-setting hover tooltips.
* **Modals** — help (`?`), image viewer, attachment picker of a post with several
  entries (files with thumbnails + names + meta, then `>>no` quoted posts with a
  `>>` badge and a one-line snippet; Enter opens a file in the viewer or a quoted
  post in the post modal), post modal (`PostModal`: meta, wrapped body with span
  colours and clickable `>>no` refs, thumbnails, and a selectable list of its own
  files and quoted posts; `Enter`/`o`/`Space` calls `open_entries_picker`, i.e.
  opens the post's attachment list like from the thread with the highlighted row
  pre-selected, or opens the single entry directly; a `>>no` pushes that post onto
  `path` so `Esc`/`Backspace` steps back, `Q` closes, `y` copies the direct post
  link), save-destination browser (`SaveModal`: folder list starting at `save_dir`,
  Enter saves into the chosen folder), theme picker, font picker, language picker.
  At most one attach/post/viewer layer is active (`app.attach`, `app.post_modal`,
  `app.viewer` are mutually exclusive); the layer underneath is suspended in
  `app.modal_past: Vec<PastModal>` (`PastModal::{Attach,Post}`) by
  `suspend_modal` and brought back by `restore_past` whenever the top layer closes
  (`Esc`/`Q` in the picker or viewer, `post_modal_back` at path length 1, `Q` in
  the post modal, an image load error). So thread → picker → post modal → its
  picker → image preview unwinds one layer per `Esc` back to the thread, and each
  layer keeps its selection. `open_entries_picker(app, post, start_idx,
  from_modal)` is the shared entry point (thread: `start_idx = 0`, `from_modal =
  false`; post modal: current `idx`, `from_modal = true`), and
  `open_viewer_file(app, view_idx)` opens the thread-wide viewer list at one
  file.
* **Post body layout** (`BodyLayout` in main.rs) — post text is wrapped word by
  word into `BodyLine`/`BodySeg` runs carrying their `SegKind` (`Text`, `Quote`,
  `Link`, `Spoiler`, `PostRef`) from `Post.spans`; `draw_body` renders the runs
  through the `Pool` with per-kind colours (`seg_color`: greentext blended toward
  `main`, links and post refs in `main`, spoilers in `sub`) and gives every
  `PostRef` run a tinted background (`POST_REF_BG`), an underline and a hit box so
  it reads as clickable. Rebuilt with the thread view on width/theme/font changes;
  the post modal caches one layout per (post, width, theme).
* **Video viewer** — video files (`.webm`, `.mp4`, … or `mime video/*`) are detected in
  `ViewItem.video`; the viewer draws the poster thumbnail (`thumb`) with an outlined
  `[press space to play via <player>]` hint, where `<player>` is `player_display(player_cmd)`
  — the command cut at the first whitespace (`mpv` → `mpv`, `vlc --fullscreen` → `vlc`)
  (outline colour is the opposite of the text brightness: dark text → light outline,
  light text → dark outline) plus download progress / state lines. `Space` / `Enter` call
  `request_play`: the file is streamed by `net::Cmd::File` (http `get_to_file`, `.part`
  file + rename, `FileProgress`/`FileReady` events) into
  `$TMPDIR/chud-img/<hash>.<ext>` (reused if already cached) and then played by the
  configured `player_cmd` (default `mpv`, `player_argv` appends the cached file path as
  the last argument, `{file}`/`{name}` are substituted when present); `stop_mpv` kills only
  chud's own `Child`. `Esc` stops mpv and closes the viewer, navigating to another
  item stops it too, `Y`/`:save` opens the save-destination browser and then uses the same
  `save_ready_file` as images (same extension fallback and `-1`/`-2` dedup; an uncached
  video is downloaded first via `save_after`, which now carries `(name, dir)`), `y`/`:copy`
  explains that videos cannot go to the clipboard.
* **Save-destination browser** (`SaveModal` in `app.save_modal`) — `Y`/`:save` in the
  viewer opens a list of folders at `save_dir` (the folder is created on open if missing;
  a relative value is resolved against the cwd). Rows are `SaveRow::Here` ("· this folder
  (save here)"), `SaveRow::Up` and the sorted `SaveRow::Sub(name)` subfolders (symlinks to
  directories count as folders). `j`/`k`, PgDn/PgUp, Home/Shift-G, wheel and hover move
  the selection, `Space`/`l`/`Right` descends (a click does the same), `Enter`/`o` saves
  into `dest(idx)` (a click on `Here` does the same), `Backspace`/`Left` goes to the
  parent, `Esc`/`q` cancels. The list scrolls within a clipped view rect that leaves room
  for the footer, which shows the key hint (`Space — open folder · Enter — save here ·
  Esc — cancel`) because the viewer hides the app footer; the title shows the current
  path with `~` and left-side truncation (`fit_path_left`).

* **Link copying and `>>no` interaction** — `y` outside the modals copies the
  thread link (`sites::thread_url`, from the open thread or the selected catalog
  row) into the SDL clipboard (`app.clipboard.set_clipboard_text`), `y` in the post
  modal copies the direct post link (`sites::post_url`), the status line reports
  the result. `>>no` references in the thread body are clickable through the
  per-frame `app.ref_hits` boxes; in the post modal through `PostModal.ref_hits`.
  `post_entries` builds a post's picker/modal rows: its non-empty files in
  viewer order (`viewer_base_of` maps them to `Viewer::idx`), then its
  `Post.refs` with the first line of the quoted post (`post_snippet`) or a
  "post not found" note. One file opens the viewer, one `>>no` opens the modal,
  nothing shows a status message.

### Adaptive layout
* width ≥ 1100 px — two columns: list on the left (40%), open thread on the right;
* otherwise a single column with screen-by-screen navigation;
* header: title + right-hand `theme` label; footer: status/command line (plus a
  small "? — help" reminder when there is room);
* every row height is derived from the loaded font's metrics, not from fixed
  constants; long strings are truncated by measured width.

### Text and virtualisation
* `ttf::TextEngine::new(&texture_creator)`; `create_text(&font, text)`,
  `set_wrap_width(w)`, `set_color(..)`, `draw(canvas, x, y)`.
* A pool of `ttf::Text` slots (`Pool`) is reused per frame, keyed by font pointer so
  the weight can never get stuck on a previously used font; on a font change the
  pool and the thread layout are dropped so nothing holds a dangling font pointer.
* Text is always drawn at whole-pixel coordinates (`round()` in `Pool::put`):
  SDL_ttf distorts small glyphs (visibly Iosevka at 13 px in the footer) when the
  draw position is fractional.
* A thread becomes `Vec<PostSlots>` (meta, wrapped body, image block) plus the
  fitted meta strings, all precomputed once; rebuilt on thread, width/theme change
  or a font reload, but **not** when thumbnails arrive (textures live in
  `App.images`, independent of the layout). Only visible posts are drawn
  (virtual scrolling by `offset_y`), so opening a 900-post thread does not re-fit
  every meta line each frame.
* Selection highlight: filled row (`sub_alt`/`main` with alpha) plus a left accent
  bar (`main`).
* Images: `HashMap<String, Texture>` cache; visible items request the image
  through `net`, the arrived bytes are written to `$TMPDIR/chud-img/<hash>.<ext>`
  and loaded with `load_texture`.

### Vim keys
| key | action |
|---|---|
| `j`/`k`, `↓`/`↑` | next/previous item (site/board/thread/post) |
| `gg`/`G` | top/bottom |
| `Ctrl-D`/`Ctrl-U` | half page down/up |
| `Enter`/`o` | select (site → boards → catalog → thread; in a thread, open the post's image) |
| `i` | open the selected post's image |
| `h`/`Esc`/`Backspace` | back one level |
| `Tab` | switch focus list ↔ thread (wide window) |
| `b` | site list |
| `r` | reload |
| `T`/`Shift-T` | next/previous theme |
| `s` | settings |
| `?`, `:help` | help modal |
| `:` | command line (`:q`, `:theme`, `:set …`, `:copy`, `:save`) |
| `q` | quit |

Image viewer keys: `n`/`p` (or `j`/`k`) next/previous, `y`/`:copy` clipboard,
`Y`/`:save` save (via the folder browser: `Space` open folder, `Enter` save here,
`Esc` cancel), `Esc`/`q`/`Enter` close.

Mouse: motion (hover preview/selection), left click (activate), wheel (scroll lists
and pickers).

### Settings screen (`s`)
Rows: `site`, `theme`, `font`, `lang`, `proxy`, `proxy_all`, `proxy_sites`,
`firefox_profile`, `user_agent`, `save_dir`, `player_cmd`. `j/k` or the wheel scroll, `Enter`
edits a text field, toggles `proxy_all`, or opens the picker for theme/font/lang,
`Esc` saves and closes. Any value can also be set with `:set <key> <value>`; both
paths go through one `apply_setting`. Hovering a row shows its description as a
tooltip for the row under the cursor, and the keyboard-selected row shows the same
tooltip when the pointer has not really moved (`App.mouse_active`: set by an actual
`MouseMotion` with non-zero deltas or a click, cleared by any `KeyDown`). Without
room under the list the keyboard tooltip sits next to the selected row. The box is
placed and clamped in window coordinates (flips above the pointer near the bottom,
widens for tall descriptions) so it stays inside the body area.

## 9. Themes (theme.rs)

49 palettes (bg / main / sub / subAlt / text) — e.g. `serika dark`, `serika light`,
`dracula`, `nord`, `gruvbox`, `catppuccin`, `tokyo night`, `monokai`,
`solarized dark`, `materia`, `olivia`, `rose pine`, `flexoki`, `github`,
`hackerman`, `vscode`, `zenburn`, and so on; each is a self-contained entry in the
`THEMES` slice. The palette applies to everything: background, text, borders,
selection, status. `Theme::resolved()` lifts foregrounds to WCAG ratios
(main ≥ 5.0, sub ≥ 5.5, text ≥ 8.0 against `bg`), leaving `bg`/`sub_alt` raw; the
picker swatches show the raw palette colours.

## 10. Internationalisation (i18n.rs)

`Lang::{Ru,En,De,Es,Fr,Zh}`; the translation table maps the exact Russian source
string to `[en, de, es, fr, zh]`, so lookups are mechanical and a missing key falls
back to the Russian text. `tr(lang, key)` and `tf(lang, key, &[("name", value)])`
handle formatting. `lang` is a config field (default `en`), a settings row and a
modal picker with live preview. Unit tests verify table completeness, language
parsing, and that no Cyrillic string literal in the UI source is missing from the
table. Scripts the UI font lacks (Chinese) fall back to a fontconfig match
(`fc-match :lang=zh-cn`) attached via `Font::add_fallback_font`.

## 11. Work order

1. [x] PLAN.md
2. [x] `config.rs`, `theme.rs`
3. [x] `cookies.rs`, `http.rs`
4. [x] `model.rs`, `htmltext.rs`
5. [x] `sites.rs` (chan4, dvach, vichan_a, vichan_b)
6. [x] `net.rs` (worker)
7. [x] `main.rs`: window, font, rendering, vim, screens, settings, themes
8. [x] `cargo build`, run under Xvfb, screenshots
9. [x] CLI network check: `chud --fetch <site> <board> [no]` (no GUI)
10. [x] mouse support, settings tooltips, theme/font/language pickers
11. [x] font-metric-driven layout, adaptive truncation
12. [x] i18n (en/ru/de/es/fr/zh) + English documentation

## 12. Verified live after implementation

* `cargo test` — 17 tests (htmltext, 4 adapters, config, theme contrast, i18n).
* `--fetch dvach b` → 212 threads; `--fetch 4chan b` → 150 (through Tor);
  `--fetch lainchan tech` → 90; `--fetch leftypol games` → 360 (cookie + Tor);
  `--fetch endchan pol` → 160; `--fetch kohlchan int` → 300.
* `--fetch leftypol games 49358`, `--fetch 4chan b 958366613` — threads with files.
* GUI under Xvfb: sites → boards (158) → catalog /b/ (212) → thread with highlight
  and loaded thumbnails (through mirror redirects if any).
* Theme picker (49 palettes, live preview, swatches), font picker (14 system
  monospace families + samples, live reload), language picker (6 languages with flag
  emoji rendered from the system colour emoji font, live
  preview, saved to config), settings tooltips, mouse hover/click/wheel, image
  viewer with clipboard copy and save.
* Found and fixed along the way: truncated 4chan answer without the proxy
  (→ need_proxy), `socks5` without `h` not resolving kohlchan (→ socks5h), an
  infinite loop in htmltext on a lone `<`, a panic on a UTF-8 boundary split,
  row overlaps in the catalog, pooled text keeping a stale bold font, and hover
  tooltips hitting scrolled-out settings rows.

## 13. Known limitations

* Posting is implemented for dvach (emoji captcha + file uploads) and lainchan
  (hidden anti-bot form fields; no captcha, up to 3 files); 4chan and other
  sites are read-only, and passcodes/search are not supported.
* No on-disk image cache (session memory only), no GIF/WebM animation.
* No text selection inside posts (the `>>refs` are parsed but not clickable yet).
* `soyjak.st` is not supported (truncated JSON).
* Only monospace fonts are listed by the font picker (the layout assumes them).

## 14. Verification

* `cargo build --release`, `cargo test`.
* `xvfb-run -s "-screen 0 1400x900x24" target/debug/chud` + `scrot` screenshot.
* CLI fetch: `chud --fetch dvach b`, `--fetch 4chan b`,
  `--fetch leftypol games` (proxy + cookies), `--fetch endchan pol` (Tor).

## 15. Deliberately out of scope for now

Posting on 4chan and vichan sites other than lainchan, passcodes, search,
soyjak.st, on-disk image cache, vim-style text selection (hit-testing via
`TTF_GetTextSubStringForPoint` is left as a hook for later).


## Composer (external editor) and posting

`i` opens a post composer for the current board/thread (`thread = 0` for a new
thread) on dvach or lainchan; other adapters refuse with a status message.
`Config.editor_cmd` (or `$VISUAL`/`$EDITOR`/`vi`) is spawned with a unique temp
file under `$TMPDIR` whose `#chud` lines explain the format in the UI language.
On dvach the template contains a `:captcha ? ? ? ?` line (four placeholders);
on lainchan it contains only the post text area and the `:send` / `:cancel`
markers. `ComposeModal.needs_captcha` selects the flow.

For dvach, while the composer is open `Cmd::CaptchaStart` fetches a fresh
captcha through `posting.rs`; `Ev::Captcha` pushes the challenge and 8 keyboard
PNGs into the shared texture cache under `captcha://<req>/...` keys and stores
the id, proof-of-work challenge and keyboard base64 identities in
`ComposeModal.captcha`. `draw_compose_modal` renders the challenge picture, the
numbered keyboard icons, the parsed `:captcha` line, errors and the wrapped text
preview (it covers the app footer, so it draws its own status/hint; while open
only `Esc` is handled in chud and mouse events are ignored).

A ~200 ms poll reads the file, strips `#chud` lines, recognises `:captcha`,
`:send` and `:cancel`, extracts `file://` tokens into attachments (percent
decoding; tokens removed from the text) and previews the body. For dvach the
`:captcha` answer is four tokens: icon numbers 1–8 (0-based indices sent to the
worker) or the universal, language-independent token `-1` for a shape absent
from the keyboard; `?` placeholders and out-of-range tokens are validation
errors; `Cmd::Post` carries the post text, files, captcha id/challenge, initial
keyboard and selected indices and the modal stays open (posting flag) so a
`CaptchaRetry` can refresh the captcha. For lainchan `:send` needs no captcha
and sends `Cmd::Post` straight away with empty captcha fields; the worker runs
`post_lainchan` (anti-bot form parse + `/post.php` multipart with `file1`…).
`Ev::Posted` closes/deletes the temp file on success (showing the post number,
reloading the thread and selecting the sent post via `pending_post`), or
stores the localized error and lets the user edit the file again. `:cancel`,
deleting the temp file or `Esc` cancels and kills only chud's own editor child
process.
