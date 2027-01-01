//! Background network worker: UI sends commands, receives events. Never blocks the UI.

use std::sync::mpsc::{channel, Receiver, Sender};

use crate::config::{Config, SiteCfg};
use crate::cookies;
use crate::http::Client;
use crate::model::{Board, Thread};
use crate::sites::site_for;

pub enum Cmd {
    Boards(String),
    Catalog(String, String),
    Thread(String, String, u64),
    Image(String, String),
    File(String, String, std::path::PathBuf),
}

pub enum Ev {
    Boards(String, Result<Vec<Board>, String>),
    Catalog(String, String, Result<Vec<Thread>, String>),
    Thread(String, String, u64, Result<Thread, String>),
    Image(String, Result<Vec<u8>, String>),
    FileProgress(String, u64, Option<u64>),
    FileReady(String, Result<std::path::PathBuf, String>),
}

pub(crate) fn make_client(cfg: &Config, site: &str) -> Result<(Client, SiteCfg), String> {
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
    let mut pairs = Vec::new();
    if scfg.need_cookie {
        pairs.extend(cookies::load(&cfg.firefox_profile, &host));
    }
    if let Some(ab) = &scfg.archive_base {
        let ah = host_of(ab);
        if !ah.is_empty() && ah != host {
            pairs.extend(cookies::load(&cfg.firefox_profile, &ah));
        }
    }
    let cookie = cookies::header(&pairs);
    let proxy = if cfg.use_proxy(site) {
        Some(cfg.proxy.as_str())
    } else {
        None
    };
    Ok((Client::new(proxy, &cfg.user_agent, cookie), scfg))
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
