# chud

Imageboard reader in Rust + SDL3: 4chan, dvach (makaba) and vichan instances
(lainchan, leftypol, endchan, kohlchan).

Vim-style controls, adaptive layout (one or two panes), colour palettes,
configurable SOCKS/HTTP proxy, cookie import from a Firefox profile,
a font picker driven by fontconfig, and a UI translated into six languages.

<p align="center">
  <img src="docs/themes.gif" alt="A wide chud window showing the 2027 Happy New Year thread on 4chan /a/ in all 49 built-in colour themes">
</p>

<p align="center">
  <sub>all 49 built-in colour themes in a wide 4chan /a/ thread — the 2027 Happy New Year thread — <code>T</code> / <code>Shift-T</code> cycle them, 1 s per frame</sub>
</p>

## Sites

| Site | Adapter / base | Boards, catalog and thread | Images | Posting | Access |
| --- | --- | --- | --- | --- | --- |
| **4chan** | `chan4`, `a.4cdn.org` | read; closed boards fall back to `archived.moe` | live images (`i.4cdn.org`); archive gives thumbnails/previews | no (read-only) | Firefox profile cookies to pass Cloudflare for the archive |
| **dvach** | `dvach`, `2ch.su` (also `2ch.org`) | read; `/test/` added to the board list | read | **yes**: replies and new threads, multiple files | posting cookies kept in `~/.config/chud/cookies.json` |
| **lainchan** | `vichan_a`, `lainchan.org` | read; Greek board codes (`/λ/`, `/Δ/`, `/Ω/`), `extra_files`, `/test/` added | read | **yes**: replies and new threads, up to 3 files | — |
| **leftypol** | `vichan_a`, `leftypol.org` | read (`files[]`) | read (webp) | no (read-only) | Firefox profile cookies and UA to pass Cloudflare |
| **endchan** | `vichan_b`, `endchan.org` | read | read | no (read-only) | — |
| **kohlchan** | `vichan_b`, `kohlchan.net` | read | read | no (read-only) | — |

## Requirements

Build:

* Rust toolchain (stable) with `cargo` — `pacman -S rust` or
  [rustup](https://rustup.rs).
* SDL3 with the ttf and image add-ons (system libraries, the `sdl3` crate links
  against them):
  * Arch Linux: `sudo pacman -S sdl3 sdl3_ttf sdl3_image`
  * other distributions: install the SDL3 ≥ 3.2, SDL3_ttf and SDL3_image
    packages (or build them from source; `pkg-config` finds them).

Runtime (all optional, the reader starts without them):

* `xclip` — clipboard copy of images (`y` in the viewer); without it the status
  line reports the launch failure. Text links (`y` in a thread or the post modal)
  go through SDL's own clipboard, so they need no external tool.
* `mpv` (or another player set through `player_cmd`) — video playback.
* `fontconfig` (`fc-match`, `fc-list`) — default monospace font and the font
  picker list.
* Firefox profile with `cookies.sqlite` — only needed for sites that require a
  Cloudflare `cf_clearance` cookie (4chan archive fallback, leftypol).

## Build and install

```sh
git clone <repo> chud && cd chud
cargo build --release            # binary: target/release/chud
./target/release/chud            # run the GUI
```

Install into `~/.cargo/bin` (or use `sudo install -Dm755 target/release/chud
/usr/local/bin/chud`):

```sh
cargo install --path .
chud
```

A debug build without optimizations is `cargo build` →
`target/debug/chud`.

On Arch Linux a `PKGBUILD` is provided in `packaging/archlinux/`; build and
install the package from there with `makepkg -si`.

## Command-line mode

A network smoke test that prints the parsed result and exits without opening a
window (useful to check the proxy/cookies before starting the GUI):

```sh
chud --fetch <site> boards         # board list (first 12 boards)
chud --fetch <site> <board>        # catalog (first threads)
chud --fetch <site> <board> <no>   # thread
# examples: --fetch dvach b, --fetch 4chan b, --fetch leftypol games,
#           --fetch endchan pol
```

`CHUD_DEBUG=1` prints HTTP and mouse-wheel debug lines to stderr.

### Open a thread from a link

```sh
chud https://2ch.su/b/res/339530409.html
chud 'https://boards.4chan.org/a/thread/293154750#p293155000'
chud https://archived.moe/gif/thread/31626732/
```

`chud <link>` opens the GUI directly at that thread: the site named in the
`sites` config is selected (the link does not have to match the saved `site`),
the board catalog is loaded for the list pane and the thread is opened with its
post selected and scrolled into view when the link carries a post anchor.
Understood links are the ones `y` copies, plus their web variants:

* dvach — `https://2ch.su/<board>/res/<thread>.html[#<post>]` or the `2ch.org` mirror
* 4chan — `https://boards.4chan.org/<board>/thread/<thread>[#p<post>]`
  (also `boards.4channel.org`, `4chan.org`, scheme-less `2ch.su/...`)
* vichan (lainchan, leftypol, endchan, kohlchan) —
  `https://<host>/<board>/res/<thread>.html[#q<post>]`
* the 4chan archive fallback — `https://archived.moe/<board>/thread/<thread>/`
  and the post permalink `https://archived.moe/<board>/post/<post>/` (the post
  number is resolved to its thread through the archive API)

An unknown or unsupported link prints `unknown thread link: …` and the usage to
stderr and exits with status 2. Opening a link does not rewrite the saved
`site` in `config.json`.

## First run

`chud` starts on the site list (4chan, dvach, lainchan, leftypol, endchan,
kohlchan) with the address, adapter kind and "proxy" / "Firefox cookies" tags.
`Enter` on a site → board list, `Enter` on a board → catalog, `Enter` on a
thread → thread; inside a thread `i` / `Enter` opens the selected post's file
in the viewer, `h` / `Esc` / `Backspace` step one level back, `b` jumps to the
site list.

The first run writes a default config to `~/.config/chud/config.json`. A config
left by the previous name of the reader (`~/.config/chanreader/config.json`) is
copied there once automatically, so proxy, site and font settings survive the
rename. Defaults are only a seed: `proxy` is empty (no proxy unless an address is
written), `firefox_profile` and `user_agent` are detected under
`~/.mozilla/firefox`, the font comes from `fc-match monospace`, `lang` is `en`.

While the board list loads the pane shows "loading boards…", on failure it shows
the error text plus hints (check the proxy / Firefox profile in `s`, retry with
`r`, switch the site with `:set site <site>`). The bottom line carries nothing
superfluous: at startup it shows the short status "choose a site", afterwards
only the result of the last action; pressing `:` turns it into the command line,
and editing a settings field shows the value there. Text entry goes through SDL
text input, so Shift and the active keyboard layout work (`Shift+[` gives `{`). The full hotkey/command
reference lives only in the `?` / `:help` modal. The right corner of the bottom
line has a short "? — help" reminder (skipped when the window is too narrow).
The header and site rows are truncated by measured width with "…", so nothing
spills out of a narrow window.

## Configuration

`~/.config/chud/config.json` (pretty-printed JSON, every field optional):

| field | meaning |
|---|---|
| `site` | default site (`dvach`, `4chan`, `lainchan`, `leftypol`, `endchan`, `kohlchan`) |
| `theme` | colour palette (`catppuccin`, `olivia`, `dracula`, … — see `src/theme.rs`) |
| `lang` | interface language: `en`, `ru`, `de`, `es`, `fr`, `zh` (default `en`) |
| `proxy` | SOCKS/HTTP proxy, e.g. `socks5h://127.0.0.1:9050`; empty = direct |
| `proxy_all` | `on` — send all traffic through the proxy, `off` — only `proxy_sites` / `sites.*.need_proxy` |
| `proxy_sites` | sites that need the proxy in addition to `sites.*.need_proxy` |
| `firefox_profile` | Firefox profile directory with `cookies.sqlite`; cookies are read for sites with `need_cookie`; auto-detected under `~/.mozilla/firefox/*` |
| `user_agent` | User-Agent; defaults to the version from the profile's `compatibility.ini` (cf_clearance requires the UA of the Firefox that obtained the cookie) |
| `save_dir` | folder the save-destination browser opens at for `Y` / `:save`, default `~/Pictures/chud` (`:set save_dir <dir>`); the file goes into the folder chosen in the browser |
| `player_cmd` | player command run for videos, default `mpv`; the cached file path is appended as the last argument (`mpv <file>`), `{file}` and `{name}` placeholders are expanded (`:set player_cmd <cmd>`) |
| `editor_cmd` | external editor command for writing posts (`i`); empty means `$VISUAL`, then `$EDITOR`, else `vi`; the temp file path is appended at the end or substituted for `{file}`; on dvach the template has a `:captcha` line for the captcha answer, on lainchan it does not (`:set editor_cmd <cmd>`) |
| `font` | path to the UI font; empty — pick a monospace font from the system (`fc-match monospace`) |
| `sites` | instance table: `base`, `cdn`, `kind` (`chan4`/`dvach`/`vichan_a`/`vichan_b`), `need_proxy`, `need_cookie`, `boards_url` |

All of it can also be changed inside the reader: `s` opens the settings screen
(`Enter` edits a field, toggles `proxy_all`, or opens the dropdown for `theme`,
`font` and `lang`; `Esc` saves and closes), `T` / `Shift-T` cycle themes, and the
command line accepts `:set proxy <url>`, `:set proxy_all on|off`,
`:set proxy_sites 4chan,dvach`, `:set ffprofile <dir>`, `:set ua <string>`,
`:set save_dir <dir>`, `:set player_cmd <cmd>`, `:set editor_cmd <cmd>`, `:set site <site>`, `:set font <name|path>`,
`:set lang <code>`, `:theme <name>`. Every `:set` is written to `config.json`
immediately and applies to the next request.

All config fields have serde defaults, so a partially filled or hand-edited
`config.json` still loads (missing values fall back to the defaults, unknown
fields are ignored). If the JSON is broken anyway, it is copied to
`config.json.bak-<time>` and the status line shows which field/line failed.

Adding a board that runs a supported dialect is config only: add an entry to
`sites` with `base`, optional `cdn`, `kind` (`chan4`, `dvach`, `vichan_a`,
`vichan_b`), `need_proxy`, `need_cookie` and optional `boards_url`. A new dialect
needs an adapter in `src/sites.rs`.

## Controls

| key | action |
|---|---|
| `j` / `k` | down / up through items (sites, boards, threads, posts) |
| `gg` / `G` | to the top / bottom |
| `Ctrl-D` / `Ctrl-U` | half a page down / up |
| `Enter` / `o` | choose site → board → thread; inside a thread — open the selected post's files and `>>no` replies (several entries open the picker, a single `>>no` opens the post modal) |
| `i` | write a post in the external editor (`editor_cmd`): in a thread a reply, in a catalog/board a new thread; `file://…` tokens attach files, `:send` / `:cancel` lines post or cancel; on dvach the `:captcha` line answers the captcha shown in the window (`1`-`8`, `-1` if that shape is absent), on lainchan there is no captcha (dvach and lainchan only) |
| `y` | copy a link to the clipboard: the open thread (or the thread selected in the catalog); inside the post modal — a direct link to the post shown |
| `y` / `Y` (in the image viewer) | copy the image to the clipboard / pick a folder and save (`:copy`, `:save`) |
| `h` / `Esc` / `Backspace` | back: thread → thread list → board list → site list |
| `Tab` | toggle focus between the list and the thread (wide window) |
| `b` | back to the site list (first screen) |
| `r` | reload |
| `T` / `Shift-T` | next / previous theme |
| `s` | settings (j/k — select, Enter — edit/toggle, theme, font and language are dropdowns, mouse wheel scrolls, hover shows the hint of a setting) |
| `?` or `:help` | help modal: the full list of hotkeys and commands (j/k, PgDn/PgUp scroll, Esc closes) |
| `:` | command line: `:q`, `:help`, `:theme nord`, `:set proxy socks5h://…`, `:set ffprofile /path`, `:set site 4chan`, `:set lang de` |
| `q` | quit |

Link copying and quoted posts: inside a thread (or with a thread selected in the
catalog) `y` puts its web link into the clipboard — `https://boards.4chan.org/a/thread/…`,
`https://2ch.su/b/res/….html` or `https://<vichan>/<board>/res/….html` (threads
opened from the archive fallback link to `archived.moe`); the status line shows
what was copied. A `>>no` reference inside a post body is drawn highlighted
(accent colour, tinted background and underline) and can be clicked — or opened
from the attachment picker together with the post's files — to show that post in
a modal: its meta, wrapped body (quotes, links and `>>no` refs keep their colours),
its thumbnails, and a list of its own files and quoted posts. `j`/`k` select an
entry; `Enter`/`o`/`Space` (or a click on the row) opens the post's attachment
list — the same picker as from the thread (`Post files and replies`): the files
with thumbnails and the `>>no` quoted posts of the shown post, with the
highlighted entry pre-selected; a post with a single entry opens it directly
(a file in the image viewer preview, a `>>no` follows that post). In the
picker `Enter`/`o` or a click shows the chosen file in the image viewer (the
preview) or follows the `>>no` into another post modal; `Esc` steps back
through the whole chain one layer at a time — preview → picker → post modal →
previous picker → thread (the chain of followed posts is kept too, `Backspace`
pops one followed post). `PgDn`/`PgUp`, `Home`/`Shift-G`, `Ctrl-D`/`Ctrl-U` and
the wheel scroll long posts, `Q` closes the modal; `y` inside the modal copies
a direct link to the post shown (`…/thread/123#p456` on 4chan,
`…/res/123.html#456` on dvach, `…/res/123.html#q456` on vichan,
`archived.moe/<board>/post/<no>/` for archived boards).

Writing posts (composer): `i` in a thread starts a reply, in a catalog or
board a new thread. Posting is implemented for **dvach** (2ch.su / 2ch.org) and
**lainchan**; other sites show a status message instead of opening the composer.
chud creates a temporary file and launches the configured editor (`editor_cmd`,
falling back to `$VISUAL` → `$EDITOR` → `vi`); the file path replaces `{file}`
or is appended as the last argument. The modal polls the file about five times
a second and previews its contents. The prepared template has the post text
area plus `:send` / `:cancel` markers (all `#chud:` lines are comments and are
ignored; the markers themselves are language-independent). Any `file:///path`
token anywhere in the text is collected as an attachment and removed from the
message (percent-encode spaces as `%20`).

On **dvach** the modal also shows the current captcha in its window: the
300×100 challenge picture plus the 8 keyboard icons numbered 1–8, and the
template has this extra line:

```
:captcha ? ? ? ?
```

Look at the captcha picture and replace the four `?` placeholders with the
numbers (1–8) of the keyboard icons matching the shapes, separated by spaces,
for example `:captcha 3 5 7 2`; order does not matter. If a needed shape is
**not present among the 8 icons**, write `-1` for that shape
(`:captcha 3 -1 7 2`) — `-1` is a universal token that does not depend on the
interface language; chud then fetches a fresh captcha and waits for updated
numbers. A separate line `:send` submits the post: chud solves the captcha
through the site API (following the re-randomised keyboard by the selected
icon images and solving the sha512 `2ch_challenge` proof-of-work), uploads the
attachments as multipart `file[]`, reloads the thread and selects/scrolls to
the new post. If a selected icon vanishes or the captcha is rejected, a new
captcha is loaded and the modal asks you to update `:captcha` and `:send`.

On **lainchan** there is no captcha and the template has no `:captcha` line.
On `:send` chud fetches the board/thread page, echoes the hidden anti-bot form
fields (`<form name="post">`: the `hash` and the random hidden inputs) back
with your text and password, uploads up to 3 attachments as multipart
`file1`…`file3`, reads the new post number from the redirect `Location`, then
reloads the thread and jumps to the sent post.

`:cancel` — or deleting the temp file, or `Esc` in chud — cancels.

The HTTP client keeps its own cookie jar in `~/.config/chud/cookies.json`:
cookies returned by the site (for example `usercode_auth` and
`op_<board>_<thread>` after a successful post) are saved and sent on later
requests, while cookies read from the Firefox profile are used as a read-only
fallback seed.

Image viewer: press `Enter` (or `i`) on a post with a file inside a thread — a
full-window view opens over a dimmed translucent background with the image fitted
to the window; `n`/`p` (or `j`/`k`) — next / previous image of the thread,
`y` (or `:copy`) — copy the image to the clipboard as image/png (non-PNG sources
are re-encoded through the `image` crate), `Y` (or `:save`) — save the file: a
folder browser opens at `save_dir` (default `~/Pictures/chud`) showing `· this
folder (save here)`, `.. up` and the subfolders of the current directory; `j`/`k`
selects, `Space` opens the highlighted folder, `Enter` saves into it (`-1`, `-2`, …
appended on name collisions), `Backspace`/`Left` goes up, `Esc`/`q` cancels; the
hint `Space — open folder · Enter — save here · Esc — cancel` is shown in the
footer while the browser is open. `Esc`/`q`/`Enter` — close the viewer. The caption
at the bottom shows the file
name, size, dimensions and a short key hint; the copy/save result is shown as a
toast above the caption.

Layout: a window wider than 1100 px — two panes (list on the left, thread on the
right), narrower — a single pane. The help modal (`?` / `:help`) is adaptive: its
width and columns follow the window, long text wraps, and scrolling turns on when
the height is not enough (`j`/`k`, `PgDn`/`PgUp`).

## Interface details

* **text contrast**: text colours come from the palette, but are lifted to
  readable ones (WCAG: body text ≥ 8:1, secondary ≥ 5.5:1, accents/labels ≥ 5:1
  against `bg`) — dark "sub" colours (nord, serika light, …) are brightened and
  too-light accents of light themes are darkened; backgrounds (`bg`, `sub_alt`)
  and the swatches in the theme list stay as in the palette. Covered by a unit
  test over all 49 themes.
* **settings screen** is adaptive: rows grow with the height of the wrapped value
  (long paths and the UA wrap instead of overlapping), when height is not enough
  everything scrolls (mouse wheel, `j`/`k` follow the selected row), a mouse click
  selects a row, `proxy_all` toggles on click/Enter. The description of each
  parameter (what it is for and when it matters) is shown as a tooltip when the
  pointer hovers that row; without hovering there the same tooltip is shown under
  the list for the selected row. The cursor is ignored until it really moves: after
  any key press the tooltip follows the keyboard selection again, and only an actual
  pointer movement (or click) switches it back to hover for the row under the cursor.
  The tooltip is measured
  in window coordinates: near the bottom edge it flips above the pointer, widens
  when the description is tall, and is always clamped inside the body area, so in
  a narrow window it never runs under the footer or past the edge.
* **font picker** — `Enter` on the `font` row opens a modal list of the system's
  monospace fonts: the list is rebuilt from fontconfig on every open (`fc-list`,
  nothing is hardcoded), each row shows the family name and a sample text set in
  that very font (sample fonts are loaded lazily, only for visible rows).
  Hovering / `j`/`k` immediately redraws the whole interface in that font,
  `Enter`/click applies and saves, `Esc` reverts.
* **theme picker** — a modal dropdown of all palettes: every row has five swatches
  of its palette (`bg`, `main`, `sub`, `sub_alt`, `text`) as tall as the row;
  hovering or `j`/`k` recolours the UI live (preview), `Enter`/click applies and
  saves, `Esc` restores the original; the saved theme is marked `● current` and
  an accent bar.
* **language picker** — a modal dropdown of the six languages: flag emoji, native name,
  English name and a sample phrase in that language; hovering/`j`/`k` previews the
  translation live, `Enter`/click applies and saves, `Esc` reverts. Strings the UI
  font lacks glyphs for (Chinese) fall back to a fontconfig match for the script.
* **any font without overlaps**: row heights (sites, boards, catalog), the header
  and footer bands and the "meta line → post body" spacing are derived from the
  measured metrics of the loaded font (`height()`) instead of fixed constants; the
  catalog preview is truncated by the measured height of the wrapped text (at most
  two lines) with "…". Checked on ordinary monospace fonts and on the deliberately
  tall Noto Sans CJK.
* **narrow windows**: thread and board titles, meta lines and the footer status are
  truncated by measured width with "…" (never wrapping into neighbouring rows); the
  catalog preview shrinks below 520 px and thumbnails are hidden below 320 px so
  text keeps enough room.
* **thread list** — every catalog row shows the OP thumbnail (104×96, aspect-fit,
  loaded lazily for visible rows only, a placeholder while loading); without an
  image the text uses the full row width.
* **thread posts** — every post shows the thumbnails of **all** its files, wrapped
  into a grid (each cell 150 px high, width from the file's aspect ratio capped at
  420 px; placeholders while loading), not just the first one; the post row grows
  with the grid so the selection highlight and scrolling stay exact. The body is
  laid out word by word from the parsed spans (`BodyLayout`): greentext is tinted
  toward the accent colour, links use the accent colour, spoilers are dimmed and
  `>>no` references get the accent colour, a tinted background and an underline so
  they read as clickable (`POST_REF_BG`). Reference numbers come from link anchors
  (`#456`, `#q456`, `#p456`) before any `/res/<thread>.html` path number, so a quote
  inside a dvach/vichan thread never adds the OP to the list of replies.
* **video (webm/mp4)** — opening a video file in the viewer shows its poster
  thumbnail with an outlined hint `[press space to play via <player>]` — `<player>` is the
  configured `player_cmd` cut at its first space, so the default `mpv` shows `mpv` and
  `vlc --fullscreen` shows `vlc`; the outline is dark on light text and light on dark
  text, following the current theme. `Space` / `Enter` downloads the file into the
  on-disk cache (reused across runs; progress is shown over the poster) and runs the
  configured player command (`player_cmd`, default `mpv <file>`; `{file}` / `{name}` are
  substituted when present) — only the process chud itself started is ever stopped. `Esc` closes the viewer and stops that mpv; `Y` /
  `:save` saves the video exactly like an image (same folder browser, same file name and
  `-1`/`-2` dedup suffix, copied straight from the cache without downloading again);
  `y` reports that videos cannot go to the clipboard.
* **attachment picker** — pressing `Enter`/`o` (or `i`) on a post with more than one
  entry opens a modal list of its files and `>>no` quoted posts: files show a
  thumbnail, file name, index, dimensions and size; quoted posts show a `>>`
  badge, `>>number` and the first line of the quoted post (or "post not found in
  this thread" when it is not loaded here); `j`/`k`, PgUp/PgDn, Home/Shift-G or the
  mouse wheel move the selection, `Enter`/`o` or a click opens the chosen file in
  the viewer preview or the quoted post in the post modal, `Esc`/`q` goes back to
  the modal underneath (the post modal, when the picker was opened from it) or
  closes it. A post with a single file still opens the viewer directly, a single
  `>>no` opens the post modal. The same picker is used from the post modal
  (`Enter` there), and modals stack: preview on top of picker on top of post
  modal on top of the picker it came from, `Esc` unwinding one layer at a time.
* **post modal** — shows a quoted post: meta line, wrapped body text with tinted
  greentext, accent links and highlighted/clickable `>>no` references, the post's
  thumbnails, and below a list of its own files and quoted posts (`j`/`k` select an
  entry; `Enter`/`o`/`Space`/click opens the post's attachment list (the picker
  above) with that entry selected — the same flow as from the thread, so a file
  becomes an image preview and a `>>no` follows to another post; `y` copies a
  direct post link, `Esc`/`Backspace` steps back along the followed chain or
  restores the modal underneath, `Q` closes, `PgDn`/`PgUp`/Home/Shift-G/`Ctrl-D`/
  `Ctrl-U`/wheel scroll the body). The status message (e.g. the copied link) is
  shown in the modal's own footer because the app footer is dimmed under it.
* **save-destination browser** — `Y` / `:save` in the viewer opens a modal list of
  folders starting at `save_dir`: the title shows the current path (`~` for the
  home prefix, long paths are cut from the left), the rows are `· this folder
  (save here)`, `.. up` and the subfolders of the current directory. `j`/`k`,
  PgDn/PgUp, Home/Shift-G, wheel or hover move the selection, `Space` (or `l`/`Right`,
  or a click) opens the highlighted folder, `Enter`/`o` (or a click on `· this
  folder`) saves the file into the highlighted folder, `Backspace`/`Left` goes one
  folder up, `Esc`/`q` cancels. The footer shows `Space — open folder · Enter —
  save here · Esc — cancel`; the result appears in the status line (and as a toast
  over the viewer while it is still open). An uncached video is downloaded first and
  copied into the chosen folder via `save_after`.

## Sites and adapters

Details per adapter:

* **4chan** — 71 of 77 boards answer directly (as of 2027-01). The six closed
  boards (gif, hc, hm, r, s, soc — all NSFW) are still listed in `/boards.json`
  but answer 404 on 4chan itself; for those the reader falls back to the
  FoolFuuka archive `archived.moe` (`/_/api/chan/index|thread/?board=…`) with the
  `cf_clearance` cookie from the configured Firefox profile (open the site once in
  Firefox and pass the Cloudflare check). The archive usually keeps only previews
  (`media_link` is null, the remote link redirects to the dead 4chan CDN);
  `greentext` links are parsed as quotes with post refs. 4chan posting is not
  implemented (the task captcha/Cloudflare gate needs a browser).
* **dvach** — files redirect to `2ch.su` (redirects are followed); `/test/` is
  missing from the mobile boards API, so it is appended by hand. Posting uses the
  emoji captcha shown in the composer, the SHA-512 `2ch_challenge` proof-of-work,
  multipart `file[]` uploads and a cookie jar for `usercode_auth` / OP cookies.
* **lainchan** — inline files (`tim`/`ext` plus `extra_files` for multi-file
  posts), thumbs `/{board}/thumb/{tim}.png`; `/test/` is not linked from the
  front page, so it is appended. Posting harvests the hidden anti-bot fields from
  the live `<form name="post">` and POSTs multipart fields to `/post.php` with
  `file1`..`file3` (no captcha on the current form).
* **leftypol** — `files[]` carries ready `file_path`/`thumb_path`; posting is not
  implemented.
* **endchan / kohlchan** — `vichan_b`: `postId`/`message`/`creation` (ISO) and
  `files[{originalName,path,thumb,mime}]`; posting is not implemented.

## Files on disk

* `~/.config/chud/config.json` — settings, written atomically (temp file +
  rename); a broken file is kept as `config.json.bak-<time>`.
* `~/.config/chud/cookies.json` — chud's own cookie jar (cookies received
  from sites such as `usercode_auth` and `op_<board>_<thread>`), also written
  atomically; safe to delete, Firefox `cookies.sqlite` remains a read-only
  fallback.
* `$TMPDIR/chud-img/<hash>.<ext>` — downloaded images and videos (the video
  cache reused across runs by `Space` in the viewer); safe to delete.
* Saved files go into the folder chosen in the save-destination browser (the
  browser opens at `save_dir`).

## Troubleshooting

* **boards/catalog load fails with a timeout or a "proxy" hint** — set the
  proxy address in `s` (`proxy`, e.g. `socks5h://127.0.0.1:9050`); 4chan needs it
  (`sites.4chan.need_proxy`), dvach does not. `proxy_all` decides whether every
  site or only the tagged ones use it.
* **HTTP 403 with a Cloudflare challenge** (4chan archive on a closed board,
  leftypol) — open the site in the Firefox profile named by `firefox_profile`,
  pass the check (the `cf_clearance` cookie is stored in `cookies.sqlite`), then
  press `r`; `user_agent` must match that Firefox (it is taken from
  `compatibility.ini` automatically).
* **`xclip` error on `y`** — install `xclip` (X11 clipboard helper); saving with
  `Y` does not need it.
* **`Space` in the viewer does nothing / error about the player** — install
  `mpv`, or set another command with `:set player_cmd <cmd>` (`{file}`/`{name}`
  placeholders are supported).
* **font missing / Chinese text renders as boxes** — set `font` to a font file
  path (`s` → `font` opens the fontconfig list) or install a CJK font; the UI
  falls back to a fontconfig match for scripts the main font lacks.
* **saved file is called `-1`** — the destination already has a file with that
  name, the browser never overwrites; a new name gets `-1`, `-2`, …
* **the window is a too-small single pane** — the layout switches to two panes
  above 1100 px; widen the window or use `Tab` to switch focus.

## Layout of the code

Rules for changing the code (docs move together with code, config/i18n/layout
conventions, verification) live in `AGENTS.md`.

```
src/main.rs      — event loop, state, vim keys, rendering (SDL3 + SDL3_ttf)
src/config.rs    — config (~/.config/chud/config.json)
src/i18n.rs      — UI translations (en/ru/de/es/fr/zh)
src/theme.rs     — 49 colour palettes, self-contained in code, plus WCAG contrast fixes
src/cookies.rs   — Firefox cookies.sqlite import + persistent cookie jar
src/http.rs      — ureq + SOCKS5 + cookie jar + POST/multipart + retries
src/posting.rs   — posting backends: dvach emoji captcha/PoW, lainchan anti-bot form
src/model.rs     — Board / Thread / Post / FileRef / Span
src/sites.rs     — adapters: 4chan, dvach, vichan A (lainchan/leftypol), vichan B (endchan/kohlchan)
src/htmltext.rs  — comment HTML → flat text + ranges (links, quotes, spoilers, >>refs)
src/net.rs       — background request worker (boards, catalog, thread, images, captcha, posting)
docs/themes.gif  — the README recording: a random /a/ thread in all 49 colour themes (1 s per frame)
```

## Tests

```sh
cargo test
```

Covered: HTML → text (tags, entities, `>>refs`, quotes), post normalisation of all
four adapters, config defaults/partial files/proxy rules/Firefox UA detection,
theme contrast, i18n table completeness (including a guard that scans the UI
source for hard-coded Russian literals), language parsing, the save-destination
browser (rows, `Space`/up, root, missing directory) and the legacy config
migration.
