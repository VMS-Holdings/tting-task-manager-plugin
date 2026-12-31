//! The seller's own web hosting. Photos go up there over FTP, and Coupang takes them by their address.
use crate::app::App;
use crate::db;
use crate::net::Req;
use crate::photos;
use crate::reg::{PhotoHost, Seller};
use crate::rpc::{Fault, Out, Rpc, s, user};
use chrono::Utc;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;
use suppaftp::rustls::{ClientConfig, RootCertStore};
use suppaftp::types::FileType;
use suppaftp::{FtpError, FtpResult, Mode, RustlsConnector, RustlsFtpStream};

const SECRET: &str = "photo_host";
const CONNECT: Duration = Duration::from_secs(8);
const PATIENCE: Duration = Duration::from_secs(30);
const FIELD_MAX: usize = 200;
/// Coupang takes addresses up to 200 letters, and the photo's own name comes after this.
const WEB_MAX: usize = 160;
pub const ADDRESS_MAX: usize = 200;
/// One grey dot, to see whether a photo put there opens at the address the seller wrote.
const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==";

pub struct Login {
    pub host: PhotoHost,
    pub pass: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fail {
    Offline,
    /// The hosting does not offer an encrypted connection.
    Plain,
    /// It does, and nobody vouches that it is the server the seller wrote.
    Cert,
    Login,
    Folder,
    Refused,
}

impl From<Fail> for Fault {
    fn from(f: Fail) -> Self {
        user(match f {
            Fail::Offline => "error.host_offline",
            Fail::Plain => "error.host_plain",
            Fail::Cert => "error.host_cert",
            Fail::Login => "error.host_login",
            Fail::Folder => "error.host_folder",
            Fail::Refused => "error.host_refused",
        })
    }
}

pub trait Ftp: Send + Sync {
    fn put(&self, to: &Login, files: &[(String, Vec<u8>)]) -> Result<(), Fail>;
    fn remove(&self, to: &Login, name: &str) -> Result<(), Fail>;
}

pub struct Real {
    pub roots: RootCertStore,
}

impl Default for Real {
    fn default() -> Self {
        Real { roots: RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() } }
    }
}

/// `ftp://img.shop.com:2121/` is the server `img.shop.com` at 2121.
fn server(typed: &str) -> Option<(String, u16)> {
    let bare = typed.split_once("://").map_or(typed, |(_, rest)| rest).split('/').next()?;
    let (host, port) = bare.rsplit_once(':').map_or(Some((bare, 21)), |(h, p)| Some((h, p.parse().ok()?)))?;
    (!host.is_empty()).then(|| (host.to_string(), port))
}

/// Debug builds go to `SELLER_FTP` instead.
fn target(host: &str, port: u16) -> String {
    #[cfg(debug_assertions)]
    if let Ok(mock) = std::env::var("SELLER_FTP") {
        return mock;
    }
    format!("{host}:{port}")
}

fn dial(at: impl ToSocketAddrs) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::other("no address");
    for a in at.to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, CONNECT) {
            Ok(t) => {
                t.set_read_timeout(Some(PATIENCE))?;
                t.set_write_timeout(Some(PATIENCE))?;
                return Ok(t);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// What the hosting said no to. Without any answer it is the connection that failed.
fn said(no: Fail) -> impl Fn(FtpError) -> Fail {
    move |e| match e {
        FtpError::ConnectionError(e) => {
            eprintln!("hosting {no:?}: {e}");
            Fail::Offline
        }
        // Its words may repeat the password.
        FtpError::UnexpectedResponse(r) => {
            eprintln!("hosting {no:?}: {}", r.status.code());
            no
        }
        e => {
            eprintln!("hosting {no:?}: {e}");
            no
        }
    }
}

/// Only a clear no means that the hosting has no encryption: a line that broke may be somebody's doing.
fn unsafe_line(e: FtpError) -> Fail {
    eprintln!("hosting tls: {e}");
    match e {
        // The library knows no name for 534, so the first digit is read from the answer itself.
        FtpError::UnexpectedResponse(r) if r.body.first() == Some(&b'5') => Fail::Plain,
        FtpError::ConnectionError(e) if e.kind() == ErrorKind::InvalidData => Fail::Cert,
        FtpError::SecureError(_) => Fail::Cert,
        _ => Fail::Offline,
    }
}

impl Real {
    #[expect(deprecated, reason = "it picks the one provider built in, which is the one ureq brings")]
    fn tls(&self) -> RustlsConnector {
        Arc::new(ClientConfig::builder().with_root_certificates(self.roots.clone()).with_no_client_auth()).into()
    }

    fn open(&self, to: &Login) -> Result<RustlsFtpStream, Fail> {
        let off = |e| {
            eprintln!("hosting: {e}");
            Fail::Offline
        };
        let (host, port) = server(&to.host.ftp).ok_or(Fail::Offline)?;
        let socket = dial(target(&host, port)).map_err(off)?;
        let v6 = socket.peer_addr().is_ok_and(|a| a.is_ipv6());
        let mut ftp = RustlsFtpStream::connect_with_stream(socket).map_err(said(Fail::Offline))?.passive_stream_builder(|a| dial(a).map_err(FtpError::ConnectionError));
        ftp.set_passive_nat_workaround(true);
        if v6 {
            ftp.set_mode(Mode::ExtendedPassive);
        }
        if !to.host.plain {
            ftp = ftp.into_secure(self.tls(), &host).map_err(unsafe_line)?;
        }
        ftp.login(to.host.user.as_str(), to.pass.as_str()).map_err(said(Fail::Login))?;
        ftp.transfer_type(FileType::Binary).map_err(said(Fail::Refused))?;
        if !to.host.dir.is_empty() {
            ftp.cwd(&to.host.dir).map_err(said(Fail::Folder))?;
        }
        Ok(ftp)
    }

    fn with(&self, to: &Login, run: impl FnOnce(&mut RustlsFtpStream) -> FtpResult<()>) -> Result<(), Fail> {
        let mut ftp = self.open(to)?;
        run(&mut ftp).map_err(said(Fail::Refused))?;
        let _ = ftp.quit();
        Ok(())
    }
}

impl Ftp for Real {
    fn put(&self, to: &Login, files: &[(String, Vec<u8>)]) -> Result<(), Fail> {
        self.with(to, |ftp| files.iter().try_for_each(|(name, bytes)| ftp.put_file(name, &mut bytes.as_slice()).map(|_| ())))
    }

    fn remove(&self, to: &Login, name: &str) -> Result<(), Fail> {
        self.with(to, |ftp| ftp.rm(name))
    }
}

/// An address Coupang can fetch from: https://developers.coupang.com/ko/api/products/product-creation?market=KR
pub fn is_address(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let Some((netloc, path)) = rest.split_once('/') else { return false };
    let (host, port) = netloc.split_once(':').unwrap_or((netloc, "443"));
    ["http", "https"].contains(&scheme) && ["80", "443"].contains(&port) && host.contains('.') && !host.starts_with('.') && !host.contains('@') && !path.is_empty() && url.len() <= ADDRESS_MAX && url.chars().all(|c| c.is_ascii_graphic())
}

fn keep(c: &Connection, change: impl FnOnce(&mut Seller)) -> Out<Seller> {
    let mut seller = Seller::load(c)?;
    change(&mut seller);
    db::put_setting(c, "seller", &json!(seller).to_string())?;
    Ok(seller)
}

/// The password is kept with the place it was written for and goes nowhere else.
pub fn login(app: &App, host: &PhotoHost) -> Out<Login> {
    let kept: Value = app.host.secret(SECRET)?.and_then(|k| serde_json::from_str(&k).ok()).unwrap_or_default();
    match kept["pass"].as_str() {
        Some(pass) if kept["ftp"] == host.ftp && kept["user"] == host.user => Ok(Login { host: host.clone(), pass: pass.into() }),
        _ => Err(user("error.host_login")),
    }
}

fn picture_at(app: &App, web: &str, name: &str) -> Option<Vec<u8>> {
    let r = app.http.send(Req::get(format!("{web}/{name}")).public().header("Accept", "image/*")).ok()?;
    (r.status == 200 && photos::is_picture(&r.body)).then_some(r.body)
}

/// Puts a dot up, looks at it from outside, takes it away again, and only then keeps the hosting.
pub fn connect(app: &App, args: &Value) -> Rpc {
    let of = |k| s(args, k);
    let host = PhotoHost { name: of("name"), ftp: of("ftp"), user: of("user"), dir: of("dir"), web: of("web").trim_end_matches('/').into(), plain: args["plain"] == true };
    let typed = args["pass"].as_str().unwrap_or_default();
    let all = [&host.name, &host.ftp, &host.user, &host.dir, &host.web];
    if host.ftp.is_empty() || host.user.is_empty() || all.iter().any(|v| v.len() > FIELD_MAX || v.chars().any(char::is_control)) || typed.chars().any(char::is_control) {
        return Err(user("error.host_fields"));
    }
    if !is_address(&format!("{}/a", host.web)) || host.web.len() > WEB_MAX || host.web.contains(['?', '#']) {
        return Err(user("error.host_address"));
    }
    let before = Seller::load(&app.db()?)?.photo_host;
    let to = match (typed, &before) {
        ("", Some(b)) if (&b.ftp, &b.user) == (&host.ftp, &host.user) => login(app, &host)?,
        ("", _) => return Err(user("error.host_fields")),
        _ => Login { host, pass: typed.into() },
    };
    let name = format!("photo-check-{}.png", Utc::now().timestamp_millis());
    app.ftp.put(&to, &[(name.clone(), photos::decoded(DOT)?)])?;
    let seen = picture_at(app, &to.host.web, &name);
    // Some hostings show a picture of their own for a photo that is not there.
    let missing = picture_at(app, &to.host.web, &format!("no-{name}"));
    if let Err(e) = app.ftp.remove(&to, &name) {
        eprintln!("the dot stays: {e:?}");
    }
    if seen.is_none() || seen == missing {
        return Err(user("error.host_web"));
    }
    let mut c = app.db()?;
    let tx = c.transaction()?;
    if let Some(b) = &before {
        photos::forget(&tx, b)?;
    }
    let secret = json!({ "ftp": to.host.ftp, "user": to.host.user, "pass": to.pass }).to_string();
    let seller = keep(&tx, |seller| (seller.photo_place, seller.photo_host) = ("ftp".into(), Some(to.host)))?;
    app.host.set_secret(SECRET, Some(&secret))?;
    tx.commit()?;
    Ok(json!({ "seller": seller }))
}

/// Forgets the hosting and its password. The photos stay there.
pub fn leave(app: &App) -> Rpc {
    app.host.set_secret(SECRET, None)?;
    let mut c = app.db()?;
    let tx = c.transaction()?;
    if let Some(b) = Seller::load(&tx)?.photo_host {
        photos::forget(&tx, &b)?;
    }
    let seller = keep(&tx, |seller| {
        seller.photo_host = None;
        if seller.photo_place == "ftp" {
            seller.photo_place.clear();
        }
    })?;
    tx.commit()?;
    Ok(json!({ "seller": seller }))
}
