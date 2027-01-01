# AGENTS.md — rules for working on chud

chud is a terminal-free imageboard reader: Rust + SDL3 (`sdl3 =0.24`), no async
runtime, one binary. See `README.md` (user-facing description) and `PLAN.md`
(architecture). This file is the contract for any change.

## Golden rule: code and documentation move together

**Every code change must come with the matching documentation change.**

1. If the change touches a **setting, hotkey, command, modal, site adapter or
   visible behaviour**, update the description of that setting/feature:
   * `README.md` — the user-facing table (config fields, controls, interface details).
   * `PLAN.md` — the architecture section it belongs to (adapter table, HTTP layer,
     UI section, i18n section, …).
   * In-app text: `SETTING_HELP`, `HELP_KEYS`, `HELP_IMG_KEYS`, `HELP_CMDS` in
     `src/main.rs`, plus the i18n table in `src/i18n.rs`.
2. If a setting or feature has **no description yet**, add one while you are there
   (a `SETTING_HELP` entry, a help row, a README/PLAN paragraph) instead of leaving
   it undocumented.
3. If the change adds a new setting, it needs all of: `Config` field with a default
   (no machine-specific values), a row in `settings_fields` (and a `SETTING_HELP`
   entry), an `apply_setting` arm (shared by the settings screen and `:set`), a
   `HELP_CMDS` row, and a README config-table row.
4. Translations: any new user-facing string must go through `tr(lang, "…")` /
   `tf(lang, "…", …)` and the key must exist in the `TABLE` in `src/i18n.rs` with
   all five translations. `cargo test` enforces this (`all_ui_keys_are_translated`,
   `no_hardcoded_russian_outside_table`) — the canonical key is the Russian text.
5. Remove documentation that became untrue in the same change.

## Commands

```sh
cargo build              # debug
cargo build --release    # release binary (~10 MB)
cargo test               # unit tests: adapters, htmltext, config (+ legacy migration), theme, i18n, save modal
cargo fmt && cargo clippy --all-targets
```

Existing dead-code warnings (unused `Post.op`, `Span.start/end/kind`, `FileRef.mime`
and friends) are known; do not add new ones.

## Code conventions

* **No hardcoded machine paths or user identity.** `Config::default()` must be
  portable: `proxy` empty, `firefox_profile`/`user_agent`/`font` auto-detected,
  `save_dir` derived from `$HOME`. `Config` and `SiteCfg` carry
  `#[serde(default)]`, and unknown JSON fields are ignored.
* **New site instance = config only.** `Config.sites` is a `BTreeMap`; a new board
  running a supported dialect is one entry (`base`, `cdn`, `kind`, `need_proxy`,
  `need_cookie`, `boards_url`). A new dialect needs a `sites.rs` adapter plus a
  `SiteCfg.kind` branch and unit tests on saved JSON fixtures.
* **Parsers are defensive.** All JSON goes through `serde_json::Value`; missing or
  null fields must not panic. HTML scanning (`htmltext.rs`) must always advance and
  must never slice mid-UTF-8 (`is_char_boundary`).
* **UI text**: every literal is Russian in the table key, English default UI.
  Layout strings are measured, not counted: use `fit_text` (measured truncation
  with "…") for row titles/meta and `measure_text` for right-aligned labels.
* **Layout heights come from font metrics** (`app.m_small/m_body/m_bold`,
  `head_h()`, `foot_h()`, `site_row()`, `board_row()`, `cat_row()`,
  `post_head_h()`), never from the old `HEADER_H`/`CAT_ROW` floors; a new screen
  must keep working with a tall or wide font (see the Noto Sans CJK stress case).
* **Fonts are reloaded, never mutated**: on a font change replace `Box<Fonts>`,
  reset `app.texts = Pool::default()`, drop `app.tv`, set `tv_dirty` — pooled
  `ttf::Text` objects key the font by pointer and would otherwise dangle.
* **Mouse hover is explicit**: hover-driven UI checks `App.mouse_active`, which is
  set only by a `MouseMotion` with non-zero deltas (or a click) and cleared by every
  `KeyDown`. A resting/unmoved cursor must never steal focus or show tooltips, and
  keyboard navigation takes over until the pointer really moves.
* **Scrolling lists** record hit rects (`app.*_hits`) and must clamp the scroll to
  the selection only when the selection index actually changed (`*_last` fields),
  otherwise mouse-wheel scrolling snaps back. Hover hit-testing must first check the
  pointer is inside the visible clipped view rect.
* **Theme**: read colours via `app.theme()` (`Theme::resolved()`, WCAG-corrected);
  raw `theme::THEMES` only for the picker swatches. No references to third-party
  theme collections in UI strings, comments or docs — the palette set is
  self-contained in `src/theme.rs`.
* **No `unwrap()`/`expect()` on network, filesystem or user input** outside tests;
  errors become a status line message via `tr`/`tf`.
* **Borrow checker pattern**: `fit_text(&mut app, …)` cannot be called while
  iterating `app.boards`/`app.catalog`/`app.thread` — index `0..len` and clone the
  row data first. Assign `app.theme_pick_idx` to a local before calling a `&mut app`
  helper.

## Verification

* `cargo test` (unit tests) and `cargo fmt --check` before finishing.
* Network smoke test without the GUI:
  `./target/release/chud --fetch dvach b`, `--fetch 4chan b` (needs the proxy),
  `--fetch leftypol games` (proxy + Firefox `cf_clearance` cookie).
* GUI under Xvfb:

  ```sh
  Xvfb :95 -screen 0 1200x760x24 &
  DISPLAY=:95 LIBGL_ALWAYS_SOFTWARE=1 ./target/debug/chud &
  DISPLAY=:95 xdotool search --name chud windowfocus <id>
  DISPLAY=:95 xdotool key j; scrot -o /tmp/shot.png
  ```

  Shifted punctuation arrives as `Keycode::Slash`/`Semicolon` + `Mod::LSHIFTMOD`
  (`?`, `:`); use plain `xdotool key shift+slash` after `windowfocus`.
* Stop test processes with `pkill -x chud` / `pkill -x Xvfb` — never
  `pkill -f` (it matches the shell command line itself).
* After testing, leave `~/.config/chud/config.json` in a sane state
  (`site: dvach`, no leftover test language or font).
