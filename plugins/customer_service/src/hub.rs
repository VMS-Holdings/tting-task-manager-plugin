//! Host JSON-RPC: one process for the six sections. `data.query` is `query` of the data section.
use crate::host::Host;
use crate::link::Link;
use crate::rpc::{NOT_FOUND, Rpc, USER_ERROR, scoped};
use crate::text::Texts;
use crate::{alert, assist, board, cx, data, docs, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::thread;

/// Where the plugin keeps its files, and the words of every section.
#[derive(Clone, Default)]
pub struct Home {
    pub data: PathBuf,
    pub db: PathBuf,
    pub texts: Texts,
    /// What the person set in the app's page of this plugin. Secrets are not in it.
    pub config: Value,
}

pub struct Hub {
    host: Arc<Host>,
    home: RwLock<Home>,
    data: Arc<data::app::App>,
    board: Arc<board::app::App>,
    pub(crate) alert: Arc<alert::app::App>,
    assist: Arc<assist::app::App>,
    docs: Arc<docs::app::App>,
    cx: Arc<cx::app::App>,
}

impl Hub {
    pub fn new() -> Arc<Self> {
        Arc::new_cyclic(|hub| {
            let host = Arc::new(Host::new());
            let link = |section| Link::new(section, host.clone(), hub.clone());
            Hub {
                data: Arc::new(data::app::App::new(link("data"))),
                board: Arc::new(board::app::App::new(link("board"))),
                alert: Arc::new(alert::app::App::new(link("alert"))),
                assist: Arc::new(assist::app::App::new(link("assist"))),
                docs: Arc::new(docs::app::App::new(link("docs"))),
                cx: Arc::new(cx::app::App::new(link("cx"))),
                home: RwLock::default(),
                host,
            }
        })
    }

    pub fn home(&self) -> Home {
        self.home.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn settle(&self, h: &Value) {
        let path = |k: &str| h[k].as_str().map(PathBuf::from);
        let data = path("data_dir").unwrap_or_default();
        let home = Home {
            db: crate::db::db_path(&data, h["db_path"].as_str()),
            texts: Texts::whole(&path("dir").unwrap_or_else(crate::plugin_dir)),
            data,
            config: h["config"].clone(),
        };
        *self.home.write().unwrap_or_else(|e| e.into_inner()) = home;
    }

    /// The words that mean a risk while the person has saved no list.
    pub fn risk_words(&self) -> Vec<String> {
        self.cx.risk_words(&Default::default())
    }

    pub fn has_postgres(&self) -> bool {
        self.data.pg_url().is_some()
    }

    pub fn engine(&self) -> data::engine::Engine {
        self.data.engine()
    }

    pub fn call(&self, section: &str, method: &str, args: &Value) -> Rpc {
        match section {
            "data" => self.data.call(method, args),
            "board" => self.board.call(method, args),
            "alert" => self.alert.call(method, args),
            "assist" => self.assist.call(method, args),
            "docs" => self.docs.call(method, args),
            "cx" => self.cx.call(method, args),
            _ => Err((NOT_FOUND, format!("method not found: {section}.{method}"))),
        }
    }

    /// The same lifecycle message for every section, data first: the others read it.
    /// One failing section does not keep the message from the rest.
    fn all(&self, method: &str, p: &Value) -> Rpc {
        let sent = [
            self.data.handle(method, p),
            self.board.handle(method, p),
            self.alert.handle(method, p),
            self.assist.handle(method, p),
            self.docs.handle(method, p),
            self.cx.handle(method, p),
        ];
        sent.into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map(|_| Value::Null)
    }

    pub fn methods() -> Vec<String> {
        let of = |section: &str, list: &[&str]| {
            list.iter()
                .map(|m| format!("{section}.{m}"))
                .collect::<Vec<_>>()
        };
        [
            of("data", &data::app::METHODS),
            of("board", &board::app::METHODS),
            of("alert", &alert::app::METHODS),
            of("assist", &assist::app::METHODS),
            of("docs", &docs::app::METHODS),
            of("cx", &cx::app::METHODS),
        ]
        .concat()
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        let name = || p["name"].as_str().unwrap_or_default();
        match method {
            "activate" => {
                self.all(method, p)?;
                self.settle(&p["host"]);
                Ok(
                    json!({ "methods": Self::methods(), "tools": tools::list(), "asks": tools::asking(), "left_out": tools::left_out(), "data": tools::data(self),
                        "tick": true, "page": false, "events": false }),
                )
            }
            "tool" => {
                let stamp = Some(&p["stamp"]).filter(|s| !s.is_null());
                tools::call(self, name(), &p["args"], stamp)
            }
            "tool_card" => {
                let lang = p["lang"].as_str().unwrap_or("en");
                tools::card(self, name(), &p["args"], lang)
            }
            "config_changed" => {
                self.home.write().unwrap_or_else(|e| e.into_inner()).config = p["config"].clone();
                self.all(method, p)
            }
            "tick" | "lang_changed" => self.all(method, p),
            "call" => {
                let name = p["method"].as_str().unwrap_or_default();
                let (section, m) = name
                    .split_once('.')
                    .ok_or((NOT_FOUND, format!("method not found: {name}")))?;
                self.call(section, m, &p["args"]).map_err(|(code, m)| {
                    (
                        code,
                        if code == USER_ERROR {
                            scoped(section, m)
                        } else {
                            m
                        },
                    )
                })
            }
            "page" => Ok(Value::Null),
            _ => Err((NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
}

pub fn serve() {
    let hub = Hub::new();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            hub.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            if let Some(id) = msg.get("id") {
                hub.host.send(&response(id.clone(), Ok(Value::Null)));
            }
            break;
        }
        let hub = hub.clone();
        thread::spawn(move || {
            let result = hub.handle(&method, &msg["params"]);
            if let Some(id) = msg.get("id") {
                hub.host.send(&response(id.clone(), result));
            }
        });
    }
}
