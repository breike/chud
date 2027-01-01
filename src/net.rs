//! Background network worker: UI sends commands, receives events. Never blocks the UI.

use std::sync::mpsc::{channel, Receiver, Sender};

use crate::config::{Config, SiteCfg};
use crate::cookies::{self, Jar};
use crate::http::Client;
use crate::model::{Board, Thread};
use crate::posting::{self, CaptchaChallenge, CaptchaData, PostOutcome};
use crate::sites::site_for;

pub enum Cmd {
    Boards(String),
    Catalog(String, String),
    Thread(String, String, u64),
    Image(String, String),
    File(String, String, std::path::PathBuf),
    CaptchaStart {
        req: u64,
        site: String,
    },
    Post {
        req: u64,
        site: String,
        board: String,
        thread: u64,
        text: String,
        files: Vec<std::path::PathBuf>,
        captcha_id: String,
        challenge: CaptchaChallenge,
        keyboard_b64: Vec<String>,
        target_indices: Vec<usize>,
    },
}

pub enum Ev {
    Boards(String, Result<Vec<Board>, String>),
    Catalog(String, String, Result<Vec<Thread>, String>),
    Thread(String, String, u64, Result<Thread, String>),
    Image(String, Result<Vec<u8>, String>),
    FileProgress(String, u64, Option<u64>),
    FileReady(String, Result<std::path::PathBuf, String>),
    Captcha(u64, Result<CaptchaData, String>),
    Posted(u64, Result<PostOutcome, String>),
}

pub(crate) fn make_client(cfg: &Config, site: &str) -> Result<(Client, SiteCfg), String> {
    make_client_ex(cfg, site, false)
}

fn make_client_ex(
    cfg: &Config,
    site: &str,
    seed_site_cookies: bool,
) -> Result<(Client, SiteCfg), String> {
    let scfg = cfg
        .site_cfg(site)
        .cloned()
        .ok_or_else(|| format!("unknown site {}", site))?;
    let host_of = |url: &str| -> String {
        url.split("://")
            .nth(1)
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let host = host_of(&scfg.base);
    let mut jar = Jar::load(&Config::cookies_path());
    if scfg.need_cookie || (seed_site_cookies && posting::supports_posting(&scfg)) {
        let pairs = cookies::load(&cfg.firefox_profile, &host);
        jar.seed_firefox(&host, &pairs);
    }
    if let Some(ab) = &scfg.archive_base {
        let ah = host_of(ab);
        if !ah.is_empty() && ah != host {
            let pairs = cookies::load(&cfg.firefox_profile, &ah);
            jar.seed_firefox(&ah, &pairs);
        }
    }
    let proxy = if cfg.use_proxy(site) {
        Some(cfg.proxy.as_str())
    } else {
        None
    };
    Ok((
        Client::new(proxy, &cfg.user_agent, jar, Some(Config::cookies_path())),
        scfg,
    ))
}

fn run_cmd(cfg: &Config, cmd: Cmd, ev: &Sender<Ev>) {
    match cmd {
        Cmd::Boards(site) => {
            let res = match make_client(cfg, &site) {
                Ok((http, scfg)) => {
                    let s = site_for(&scfg.kind);
                    s.boards(&http, &scfg)
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Boards(site, res));
        }
        Cmd::Catalog(site, board) => {
            let res = match make_client(cfg, &site) {
                Ok((http, scfg)) => {
                    let s = site_for(&scfg.kind);
                    s.catalog(&http, &scfg, &board)
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Catalog(site, board, res));
        }
        Cmd::Thread(site, board, no) => {
            let res = match make_client(cfg, &site) {
                Ok((http, scfg)) => {
                    let s = site_for(&scfg.kind);
                    s.thread(&http, &scfg, &board, no)
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Thread(site, board, no, res));
        }
        Cmd::Image(site, url) => {
            let res = match make_client(cfg, &site) {
                Ok((http, _)) => http.get_bytes(&url),
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Image(url, res));
        }
        Cmd::File(site, url, dst) => {
            let res = match make_client(cfg, &site) {
                Ok((http, _)) => {
                    let tx = ev.clone();
                    let u = url.clone();
                    http.get_to_file(&url, &dst, &mut |got, total| {
                        let _ = tx.send(Ev::FileProgress(u.clone(), got, total));
                    })
                    .map(|_| dst.clone())
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::FileReady(url, res));
        }
        Cmd::CaptchaStart { req, site } => {
            let res = match make_client_ex(cfg, &site, true) {
                Ok((http, scfg)) => {
                    if scfg.kind == "dvach" {
                        posting::start_captcha(&http, &scfg)
                    } else {
                        Err("captcha: posting is supported only for dvach".into())
                    }
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Captcha(req, res));
        }
        Cmd::Post {
            req,
            site,
            board,
            thread,
            text,
            files,
            captcha_id,
            challenge,
            keyboard_b64,
            target_indices,
        } => {
            let res = match make_client_ex(cfg, &site, true) {
                Ok((http, scfg)) => {
                    if scfg.kind == "dvach" {
                        posting::post_dvach(
                            &http,
                            &scfg,
                            &board,
                            thread,
                            &text,
                            &files,
                            &captcha_id,
                            &challenge,
                            &keyboard_b64,
                            &target_indices,
                        )
                    } else if posting::supports_posting(&scfg) {
                        posting::post_lainchan(&http, &scfg, &board, thread, &text, &files)
                    } else {
                        Err("posting is supported only for dvach and lainchan".into())
                    }
                }
                Err(e) => Err(e),
            };
            let _ = ev.send(Ev::Posted(req, res));
        }
    }
}

pub fn spawn() -> (Sender<Cmd>, Receiver<Ev>) {
    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let (ev_tx, ev_rx) = channel::<Ev>();
    std::thread::spawn(move || {
        while let Ok(cmd) = cmd_rx.recv() {
            // Settings are re-read from disk, so edits in the UI apply immediately.
            let c = Config::load();
            let tx = ev_tx.clone();
            std::thread::spawn(move || run_cmd(&c, cmd, &tx));
        }
    });
    (cmd_tx, ev_rx)
}
