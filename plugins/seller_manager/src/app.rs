//! The running plugin. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::net::{self, Http, Real};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, lock, s, user};
use crate::jobs::{self, Jobs};
use crate::hosting::{self, Ftp};
use crate::{db, pages, photos, reg, sell, stores, subs};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

pub struct App {
    pub host: Host,
    pub http: Box<dyn Http>,
    pub ftp: Box<dyn Ftp>,
    pub jobs: Jobs,
    /// The plugin's own folder and the file with the tables.
    home: Mutex<(PathBuf, PathBuf)>,
    refreshing: AtomicBool,
    collecting: AtomicBool,
    sending: AtomicBool,
    following: AtomicBool,
}

/// Work of one kind runs once at a time.
pub struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    fn begin(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::AcqRel)).then_some(Busy(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Everything the screen can ask for. The ones marked slow may outlast the two minutes the app gives a call, so the screen begins them with `start`.
macro_rules! calls {
    ($($name:literal => $run:expr),* $(,)?) => {
        pub const METHODS: &[&str] = &["start", "wait", $($name),*];

        fn route(name: &str) -> Option<fn(&App, &Value) -> Rpc> {
            match name {
                $($name => Some($run),)*
                _ => None,
            }
        }
    };
}

calls! {
    "state" => |app, _| Ok(json!({ "stores": stores::list(app)?, "features": subs::list(app)?, "seller": reg::Seller::load(&app.db()?)?, "steps": stores::steps(app)? })),
    "ip" => |app, _| Ok(json!({ "ip": net::my_ip(app.http.as_ref()) })),
    "features.set" => subs::set,
    "stores.connect" => stores::connect,
    "stores.rekey" => stores::rekey,
    "stores.check" => stores::check,
    "stores.refresh" => |app, _| stores::refresh(app, false),
    "stores.remove" => stores::remove,
    "stores.rename" => stores::rename,
    "stores.step" => stores::put_step,
    "stores.recent" => sell::collect::recent,
    "seller.save" => reg::save_seller,
    "photos.add" => photos::add,
    "photos.get" => photos::get,
    "photos.thumbs" => photos::thumbs,
    "photos.fetch" => photos::fetch,
    "photos.open" => photos::open,
    "photos.host" => hosting::connect,
    "photos.host_leave" => |app, _| hosting::leave(app),
    "photos.paste" => photos::paste,
    "reg.list" => |app, _| reg::list(app),
    "reg.get" => reg::get,
    "reg.save" => reg::save,
    "reg.remove" => reg::remove,
    "reg.draft" => reg::draft,
    "reg.tags" => reg::tags,
    "reg.read_url" => reg::supplier::read_url,
    "reg.read_text" => reg::supplier::read_text,
    "reg.guess" => reg::category::guess,
    "reg.categories" => reg::category::search,
    "reg.asks" => reg::category::asks,
    "reg.send" => reg::send::send,
    "reg.sale" => reg::sale::set,
    "reg.look" => reg::sale::look,
    "reg.swap" => reg::send::swap,
    "reg.live" => reg::send::live,
    "reg.naver_products" => reg::list::naver_products,
    "reg.naver_item" => reg::list::naver_item,
    "reg.learn" => reg::list::learn,
    "page.list" => |app, _| pages::list(app),
    "page.get" => pages::get,
    "page.save" => pages::save,
    "page.remove" => pages::remove,
    "page.write" => pages::write,
    "page.words" => pages::words,
    "page.export" => pages::export,
    "sell.orders" => |app, _| sell::orders(app),
    "sell.collect" => |app, _| sell::collect::run(app, true, false),
    "sell.confirm" => sell::collect::confirm,
    "sell.goods_save" => sell::goods_save,
    "sell.slip" => sell::slip,
    "sell.numbers_read" => sell::parcels::read,
    "sell.number_put" => sell::parcels::put,
    "sell.number_pick" => sell::parcels::pick,
    "sell.send" => sell::parcels::send,
    "sell.profit" => sell::profit::read,
    "sell.ads_read" => sell::profit::ads_read,
    "sell.ads_daily" => sell::profit::ads_daily,
}

/// What only the seller does, on the screen.
fn left_out() -> Value {
    json!({
        "photos.host": "It takes the password of the seller's hosting, which only the seller types.",
        "photos.host_leave": "It deletes that password, and only the seller can give it again.",
        "photos.paste": "Only the seller knows where these photos are, and writes it while listing a product.",
        "stores.rename": "It is the seller's own label for a store.",
        "stores.step": "It is where the seller stopped on the connecting screen.",
        "stores.recent": "The connecting screen asks it once, to show that orders can be read.",
        "reg.look": "The screen asks it to follow what the stores changed.",
        "reg.sale": "It stops or starts sales at a real store, which the seller does by hand.",
    })
}

impl App {
    pub fn new(http: Box<dyn Http>, ftp: Box<dyn Ftp>) -> Arc<Self> {
        Arc::new(App { host: Host::default(), http, ftp, jobs: Jobs::default(), home: Mutex::default(), refreshing: AtomicBool::default(), collecting: AtomicBool::default(), sending: AtomicBool::default(), following: AtomicBool::default() })
    }

    #[cfg(test)]
    pub fn at(http: Box<dyn Http>, ftp: Box<dyn Ftp>, db: PathBuf) -> Arc<Self> {
        let app = App::new(http, ftp);
        *lock(&app.home) = (db.parent().unwrap().into(), db);
        app
    }

    pub fn db(&self) -> Out<Connection> {
        let file = lock(&self.home).1.clone();
        Ok(db::open(&file)?)
    }

    pub fn data(&self) -> PathBuf {
        lock(&self.home).0.clone()
    }

    /// A file the screen handed over. Only ones the app put in the plugin's own folder are read.
    pub fn dropped(&self, path: &str) -> Out<PathBuf> {
        let missing = |_| user("error.file");
        let home = self.data().canonicalize().map_err(missing)?;
        let full = home.join(path).canonicalize().map_err(missing)?;
        if full.starts_with(&home) { Ok(full) } else { Err(user("error.file")) }
    }

    pub fn refreshing(&self) -> Option<Busy<'_>> {
        Busy::begin(&self.refreshing)
    }

    pub fn collecting(&self) -> Option<Busy<'_>> {
        Busy::begin(&self.collecting)
    }

    pub fn sending(&self) -> Option<Busy<'_>> {
        Busy::begin(&self.sending)
    }

    pub fn following(&self) -> Option<Busy<'_>> {
        Busy::begin(&self.following)
    }

    fn activate(&self, h: &Value) -> Rpc {
        let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
        let file = db::db_path(&data, h["db_path"].as_str());
        *lock(&self.home) = (data, file);
        Ok(json!({ "methods": METHODS, "tick": true, "page": false, "events": false, "tools": [], "left_out": left_out() }))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let run = route(name).ok_or_else(|| Fault(NOT_FOUND, format!("method not found: {name}")))?;
        subs::guard(self, name)?;
        run(self, args)
    }

    /// What goes on while no screen is open.
    fn tick(&self) {
        let done = [stores::refresh(self, true).map(|_| ()), reg::sale::follow(self), sell::collect::run(self, false, true).map(|_| ()), sell::forget(self), photos::sweep(self)];
        for f in done.into_iter().filter_map(Result::err) {
            eprintln!("tick: {}", f.1);
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => match p["method"].as_str().unwrap_or_default() {
                "start" => jobs::start(self, s(&p["args"], "method"), p["args"]["args"].clone()),
                "wait" => jobs::wait(self, &p["args"]),
                name => self.call(name, &p["args"]),
            },
            // The app waits for a tick to end, and the marketplaces may be slow.
            "tick" => {
                let (app, keys) = (self.clone(), self.host.ahead(&stores::secret_keys(self).unwrap_or_default()));
                thread::spawn(move || {
                    keys.hold();
                    app.tick();
                });
                Ok(Value::Null)
            }
            "config_changed" | "lang_changed" | "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

/// Each request runs on its own thread, so a slow marketplace does not hold up the screen.
pub fn serve() {
    let app = App::new(Box::new(Real), Box::new(hosting::Real::default()));
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), Ok(Value::Null)));
            }
            break;
        }
        let app = app.clone();
        thread::spawn(move || {
            let result = jobs::caught(|| app.handle(&method, &msg["params"]));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
