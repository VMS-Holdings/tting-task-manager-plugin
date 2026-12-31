//! Hands a mail to the person's mail server (RFC 5321). The connection is always encrypted and the server's certificate checked:
//! a server that offers neither gets no password.
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

const CONNECT: Duration = Duration::from_secs(10);
/// How long the server may take for one answer. It may check a large mail before it takes it.
const ANSWER: Duration = Duration::from_secs(45);
/// The port on which the connection is encrypted from the first byte. On any other one it begins with STARTTLS.
const ENCRYPTED: u16 = 465;
const LONGEST: usize = 64 * 1024;
/// Any answer from 200 to 299.
const ANY_YES: u16 = 200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trouble {
    Connect,
    Time,
    Encryption,
    Login,
    Sender,
    Recipient,
    Large,
    Refused,
    /// It was sent whole, and no answer came: it may have arrived.
    Unsure,
}

impl Trouble {
    pub fn key(self) -> &'static str {
        match self {
            Trouble::Connect => "error.mail_connect",
            Trouble::Time => "error.mail_time",
            Trouble::Encryption => "error.mail_tls",
            Trouble::Login => "error.mail_login",
            Trouble::Sender => "error.mail_sender",
            Trouble::Recipient => "error.mail_recipient",
            Trouble::Large => "error.mail_large",
            Trouble::Refused => "error.mail_refused",
            Trouble::Unsure => "error.mail_unsure",
        }
    }
}

type Sent<T> = Result<T, Trouble>;

fn trouble(e: &std::io::Error) -> Trouble {
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Trouble::Time,
        // What `rustls` finds wrong, such as a certificate for another server.
        ErrorKind::InvalidData => Trouble::Encryption,
        _ => Trouble::Connect,
    }
}

pub struct Server {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

/// The conversation with the server, over whatever carries it.
pub struct Talk<S> {
    stream: S,
    heard: Vec<u8>,
    can: Vec<String>,
}

impl<S: Read + Write> Talk<S> {
    pub fn new(stream: S) -> Self {
        Talk { stream, heard: vec![], can: vec![] }
    }

    fn line(&mut self) -> Sent<String> {
        loop {
            if let Some(at) = self.heard.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.heard.drain(..=at).collect();
                return Ok(String::from_utf8_lossy(&line).trim_end().to_string());
            }
            if self.heard.len() > LONGEST {
                return Err(Trouble::Refused);
            }
            let mut some = [0; 2048];
            match self.stream.read(&mut some) {
                Ok(0) => return Err(Trouble::Connect),
                Ok(n) => self.heard.extend(&some[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(trouble(&e)),
            }
        }
    }

    /// The code of an answer and its lines.
    fn answer(&mut self) -> Sent<(u16, Vec<String>)> {
        let mut lines = vec![];
        loop {
            let line = self.line()?;
            let code: u16 = line.get(..3).and_then(|c| c.parse().ok()).ok_or(Trouble::Refused)?;
            lines.push(line.get(4..).unwrap_or_default().to_string());
            if line.as_bytes().get(3) != Some(&b'-') {
                return Ok((code, lines));
            }
            if lines.len() > 200 {
                return Err(Trouble::Refused);
            }
        }
    }

    fn say(&mut self, line: &str) -> Sent<()> {
        self.stream.write_all(format!("{line}\r\n").as_bytes()).and_then(|()| self.stream.flush()).map_err(|e| trouble(&e))
    }

    /// Says a line and needs the answer `good`. `named` is what stands in the log: never a password.
    fn ask(&mut self, line: &str, named: &str, good: u16, or: Trouble) -> Sent<()> {
        self.say(line)?;
        let (code, _) = self.answer()?;
        if code == good || (good == ANY_YES && code / 100 == 2) {
            return Ok(());
        }
        eprintln!("mail: {named} was answered with {code}");
        Err(if matches!(code, 552 | 523) { Trouble::Large } else { or })
    }

    fn greet(&mut self) -> Sent<()> {
        match self.answer()?.0 {
            220 => self.hello(),
            _ => Err(Trouble::Refused),
        }
    }

    fn hello(&mut self) -> Sent<()> {
        self.say("EHLO [127.0.0.1]")?;
        let (code, lines) = self.answer()?;
        self.can = lines.into_iter().skip(1).map(|l| l.to_uppercase()).collect();
        if code == 250 { Ok(()) } else { Err(Trouble::Refused) }
    }

    /// Asks for encryption and gives back what the encrypted connection goes over.
    fn encrypt(mut self) -> Sent<S> {
        self.greet()?;
        if !self.can.iter().any(|c| c == "STARTTLS") {
            return Err(Trouble::Encryption);
        }
        self.ask("STARTTLS", "STARTTLS", 220, Trouble::Encryption)?;
        // Something already said here was not said by the server but put in on the way.
        if self.heard.is_empty() { Ok(self.stream) } else { Err(Trouble::Encryption) }
    }

    pub fn log_in(&mut self, user: &str, password: &str) -> Sent<()> {
        let ways = self.can.iter().find_map(|c| c.strip_prefix("AUTH ")).unwrap_or_default().to_string();
        let has = |way: &str| ways.split_whitespace().any(|w| w == way);
        if has("PLAIN") || !has("LOGIN") {
            return self.ask(&format!("AUTH PLAIN {}", BASE64.encode(format!("\0{user}\0{password}"))), "AUTH", 235, Trouble::Login);
        }
        self.ask("AUTH LOGIN", "AUTH", 334, Trouble::Login)?;
        self.ask(&BASE64.encode(user), "the name", 334, Trouble::Login)?;
        self.ask(&BASE64.encode(password), "the password", 235, Trouble::Login)
    }

    /// Sends one mail to all of `to`, or to nobody when the server refuses one of them.
    pub fn deliver(&mut self, from: &str, to: &[String], mail: &str) -> Sent<()> {
        self.ask(&format!("MAIL FROM:<{from}>"), "MAIL", ANY_YES, Trouble::Sender)?;
        for one in to {
            self.ask(&format!("RCPT TO:<{one}>"), "RCPT", ANY_YES, Trouble::Recipient)?;
        }
        self.ask("DATA", "DATA", 354, Trouble::Refused)?;
        let mut body = String::with_capacity(mail.len() + 16);
        for line in mail.split_inclusive('\n') {
            // A line with a single dot would end the mail.
            if line.starts_with('.') {
                body.push('.');
            }
            body.push_str(line);
        }
        if !body.ends_with("\r\n") {
            body.push_str("\r\n");
        }
        self.stream.write_all(body.as_bytes()).and_then(|()| self.stream.flush()).map_err(|e| trouble(&e))?;
        self.say(".").map_err(|_| Trouble::Unsure)?;
        let (code, _) = self.answer().map_err(|_| Trouble::Unsure)?;
        match code {
            200..=299 => Ok(()),
            552 | 523 => Err(Trouble::Large),
            _ => {
                eprintln!("mail: the mail was answered with {code}");
                Err(Trouble::Refused)
            }
        }
    }

    /// The mail is already accepted or refused: how the server takes the goodbye changes nothing.
    fn leave(mut self) {
        if self.say("QUIT").is_ok() {
            let _ = self.answer();
        }
    }
}

fn dial(server: &Server) -> Sent<TcpStream> {
    let found = (server.host.as_str(), server.port).to_socket_addrs().map_err(|_| Trouble::Connect)?;
    let mut last = Trouble::Connect;
    for at in found.take(4) {
        match TcpStream::connect_timeout(&at, CONNECT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(ANSWER)).and_then(|()| stream.set_write_timeout(Some(ANSWER))).map_err(|e| trouble(&e))?;
                return Ok(stream);
            }
            Err(e) => last = trouble(&e),
        }
    }
    Err(last)
}

#[expect(deprecated, reason = "the other provider needs a C compiler for each platform")]
fn encrypted(stream: TcpStream, host: &str) -> Sent<StreamOwned<ClientConnection, TcpStream>> {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| Trouble::Encryption)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_string()).map_err(|_| Trouble::Encryption)?;
    let connection = ClientConnection::new(Arc::new(config), name).map_err(|_| Trouble::Encryption)?;
    Ok(StreamOwned::new(connection, stream))
}

fn open(server: &Server) -> Sent<Talk<StreamOwned<ClientConnection, TcpStream>>> {
    let stream = dial(server)?;
    let mut talk = if server.port == ENCRYPTED {
        let mut talk = Talk::new(encrypted(stream, &server.host)?);
        talk.greet()?;
        talk
    } else {
        let mut talk = Talk::new(encrypted(Talk::new(stream).encrypt()?, &server.host)?);
        talk.hello()?;
        talk
    };
    talk.log_in(&server.user, &server.password)?;
    Ok(talk)
}

/// Whether the server takes the name and the password.
pub fn check(server: &Server) -> Sent<()> {
    open(server).map(Talk::leave)
}

pub fn send(server: &Server, from: &str, to: &[String], mail: &str) -> Sent<()> {
    let mut talk = open(server)?;
    talk.deliver(from, to, mail)?;
    talk.leave();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that says its lines, one after each line it hears, and keeps what it heard.
    struct Fake {
        says: Vec<&'static str>,
        ready: Vec<u8>,
        heard: Vec<u8>,
        in_mail: bool,
    }

    fn fake(says: &[&'static str]) -> Talk<Fake> {
        let mut says: Vec<_> = says.iter().rev().copied().collect();
        let ready = says.pop().unwrap_or_default().into();
        Talk::new(Fake { says, ready, heard: vec![], in_mail: false })
    }

    impl Read for Fake {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let n = self.ready.len().min(into.len()).min(7);
            into[..n].copy_from_slice(&self.ready[..n]);
            self.ready.drain(..n);
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, some: &[u8]) -> std::io::Result<usize> {
            self.heard.extend(some);
            if !self.in_mail || some == b".\r\n" {
                let next = self.says.pop().unwrap_or_default();
                self.in_mail = next.starts_with("354");
                self.ready.extend(next.as_bytes());
            }
            Ok(some.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const HELLO: &str = "220-one\r\n220 two\r\n";
    const CAN: &str = "250-mail\r\n250-SIZE 100\r\n250 AUTH LOGIN PLAIN\r\n";

    fn heard(t: &Talk<Fake>) -> String {
        String::from_utf8(t.stream.heard.clone()).unwrap()
    }

    #[test]
    fn logs_in_and_delivers() {
        let mut t = fake(&[HELLO, CAN, "235 ok\r\n", "250 ok\r\n", "250 ok\r\n", "251 ok\r\n", "354 go\r\n", "250 taken\r\n"]);
        t.greet().unwrap();
        t.log_in("me@example.com", "secret").unwrap();
        t.deliver("me@example.com", &["a@example.com".into(), "b@example.com".into()], "Subject: x\r\n\r\n.\r\n..two\r\nend").unwrap();
        let heard = heard(&t);
        assert!(heard.contains(&format!("AUTH PLAIN {}\r\n", BASE64.encode("\0me@example.com\0secret"))), "{heard}");
        assert!(heard.contains("MAIL FROM:<me@example.com>\r\nRCPT TO:<a@example.com>\r\nRCPT TO:<b@example.com>\r\nDATA\r\n"));
        assert!(heard.ends_with("\r\n\r\n..\r\n...two\r\nend\r\n.\r\n"), "{heard}");
    }

    #[test]
    fn logs_in_the_old_way_when_it_is_the_only_one() {
        let mut t = fake(&[HELLO, "250-mail\r\n250 AUTH LOGIN\r\n", "334 VXNlcg==\r\n", "334 UGFzcw==\r\n", "535 no\r\n"]);
        t.greet().unwrap();
        assert_eq!(t.log_in("me", "wrong"), Err(Trouble::Login));
        assert!(heard(&t).ends_with(&format!("AUTH LOGIN\r\n{}\r\n{}\r\n", BASE64.encode("me"), BASE64.encode("wrong"))));
    }

    #[test]
    fn says_nothing_more_without_encryption() {
        let t = |last: &[&'static str]| { let mut all = vec![HELLO]; all.extend(last); fake(&all).encrypt().map(|_| ()) };
        assert_eq!(t(&[CAN]), Err(Trouble::Encryption));
        assert_eq!(t(&["250 STARTTLS\r\n"]), Err(Trouble::Encryption), "the first line is only its name");
        assert_eq!(t(&["250-m\r\n250 STARTTLS\r\n", "454 later\r\n"]), Err(Trouble::Encryption));
        assert_eq!(t(&["250-m\r\n250 STARTTLS\r\n", "220 go\r\n250 put in on the way\r\n"]), Err(Trouble::Encryption));
        assert_eq!(t(&["250-m\r\n250 STARTTLS\r\n", "220 go\r\n"]), Ok(()));
    }

    #[test]
    fn tells_not_sent_from_not_known() {
        let deliver = |says: &[&'static str]| {
            let mut all = vec![""];
            all.extend(says);
            fake(&all).deliver("a@b.c", &["d@e.f".into()], "x\r\n")
        };
        assert_eq!(deliver(&["550 no\r\n"]), Err(Trouble::Sender));
        assert_eq!(deliver(&["250 ok\r\n", "550 nobody\r\n"]), Err(Trouble::Recipient));
        assert_eq!(deliver(&["250 ok\r\n", "250 ok\r\n", "354 go\r\n", "554 spam\r\n"]), Err(Trouble::Refused));
        assert_eq!(deliver(&["250 ok\r\n", "250 ok\r\n", "354 go\r\n", "552 large\r\n"]), Err(Trouble::Large));
        assert_eq!(deliver(&["250 ok\r\n", "250 ok\r\n", "354 go\r\n"]), Err(Trouble::Unsure));
        assert_eq!(deliver(&["250 ok\r\n"]), Err(Trouble::Connect));
    }
}
