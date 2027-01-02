//! Reading an address. Only the open internet: every name is looked up here, checked, and connected to by the address that was
//! checked, again at every redirect.
use plugin_kit::net::public_only;
use plugin_kit::rpc::{Fault, user};
use std::io::Read;
use std::time::{Duration, Instant};

pub const WAIT: Duration = Duration::from_secs(15);
const MOST: u64 = 3 * 1024 * 1024;
const AGENT: &str = "Mozilla/5.0 (compatible; video-scripts/1.0; page reader)";
const REDIRECTS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Reach {
    #[default]
    Public,
    /// Tests serve pages on this computer.
    #[cfg(test)]
    Anywhere,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lost {
    Address,
    Private,
    /// The other side is there but not ready, or the way to it broke: worth another try.
    Busy,
    Refused,
}

impl From<Lost> for Fault {
    fn from(lost: Lost) -> Self {
        user(match lost {
            Lost::Address => "error.address",
            Lost::Private => "error.private_address",
            Lost::Busy | Lost::Refused => "error.network",
        })
    }
}

pub fn is_address(text: &str) -> bool {
    !text.contains(char::is_whitespace) && url::Url::parse(text).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty()))
}

#[derive(Debug)]
pub struct Page {
    /// Without the part after `;`, in lower case. Empty when the server does not say.
    pub kind: String,
    pub charset: String,
    pub body: Vec<u8>,
}

/// Redirects are followed here, so that each address is checked like the first one.
pub fn get(url: &str, wait: Duration, reach: Reach) -> Result<Page, Lost> {
    let until = Instant::now() + wait;
    let mut url = url.trim().to_string();
    if !is_address(&url) {
        return Err(Lost::Address);
    }
    for _ in 0..=REDIRECTS {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || !is_address(&url) {
            break;
        }
        let reply = ask(&url, left, reach)?;
        let Some(to) = reply.header("location").filter(|_| (300..400).contains(&reply.status())) else {
            return read(reply);
        };
        url = url::Url::parse(&url).and_then(|u| u.join(to)).map(String::from).unwrap_or_default();
    }
    Err(Lost::Refused)
}

fn ask(url: &str, wait: Duration, reach: Reach) -> Result<ureq::Response, Lost> {
    let agent = ureq::AgentBuilder::new().timeout_connect(wait.min(Duration::from_secs(8))).timeout(wait).redirects(0).user_agent(AGENT);
    let agent = match reach {
        Reach::Public => agent.resolver(public_only),
        #[cfg(test)]
        Reach::Anywhere => agent,
    };
    agent.build().get(url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => {
            eprintln!("net: HTTP {code}");
            if code < 500 && code != 429 { Lost::Refused } else { Lost::Busy }
        }
        ureq::Error::Transport(t) => {
            eprintln!("net: {:?}", t.kind());
            let why = std::error::Error::source(&t).and_then(|s| s.downcast_ref::<std::io::Error>());
            if why.is_some_and(|w| w.kind() == std::io::ErrorKind::PermissionDenied) { Lost::Private } else { Lost::Busy }
        }
    })
}

fn read(reply: ureq::Response) -> Result<Page, Lost> {
    let said = reply.header("content-type").unwrap_or_default().to_lowercase();
    let kind = said.split(';').next().unwrap_or_default().trim().to_string();
    let charset = said.split_once("charset=").map(|c| c.1.split(';').next().unwrap_or_default().trim_matches(['"', '\'', ' ']).to_string()).unwrap_or_default();
    let mut body = vec![];
    reply.into_reader().take(MOST + 1).read_to_end(&mut body).map_err(|e| {
        eprintln!("net: {e}");
        Lost::Busy
    })?;
    if body.len() as u64 > MOST { Err(Lost::Refused) } else { Ok(Page { kind, charset, body }) }
}

/// A server on this computer that gives the answers one after another, whatever is asked: status, headers, body.
#[cfg(test)]
pub fn serve(answers: Vec<(u16, String, Vec<u8>)>) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let on = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", on.local_addr().unwrap());
    let (tell, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (status, headers, body) in answers {
            let (mut to, _) = on.accept().unwrap();
            let lines: Vec<String> = BufReader::new(&to).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
            let _ = tell.send(lines[0].split(' ').nth(1).unwrap().to_string());
            let _ = write!(to, "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n", body.len());
            let _ = to.write_all(&body);
        }
    });
    (base, asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_addresses_of_this_computer_and_other_schemes() {
        let ask = |url: &str| Fault::from(get(url, WAIT, Reach::Public).unwrap_err()).1;
        for url in ["http://127.0.0.1:1/a", "http://localhost:1/a", "http://[::1]:1/", "http://2130706433/", "http://0x7f.1/", "http://[::ffff:10.0.0.1]/"] {
            assert_eq!(ask(url), "error.private_address", "{url}");
        }
        for url in ["file:///etc/passwd", "ftp://example.com/a", "example.com", "http://", "javascript:alert(1)", ""] {
            assert_eq!(ask(url), "error.address", "{url}");
        }
    }

    #[test]
    fn follows_five_redirects_and_no_more() {
        let to = |n: usize| (302, format!("Location: /{n}\r\n"), vec![]);
        let end = (200, "Content-Type: Text/HTML; Charset=\"EUC-KR\"\r\n".to_string(), b"ok".to_vec());
        let (base, asked) = serve((1..=5).map(to).chain([end]).collect());
        let page = get(&base, WAIT, Reach::Anywhere).unwrap();
        assert_eq!((page.kind.as_str(), page.charset.as_str(), page.body.as_slice()), ("text/html", "euc-kr", b"ok".as_slice()));
        assert_eq!(asked.iter().last().unwrap(), "/5");
        let (base, _asked) = serve((1..=6).map(to).collect());
        assert_eq!(get(&base, WAIT, Reach::Anywhere).unwrap_err(), Lost::Refused);
    }

    #[test]
    fn a_redirect_is_checked_like_the_first_address() {
        let (base, _asked) = serve(vec![(302, "Location: file:///etc/passwd\r\n".into(), vec![])]);
        assert_eq!(get(&base, WAIT, Reach::Anywhere).unwrap_err(), Lost::Refused);
    }

    #[test]
    fn failures_are_told_apart() {
        let status = |code: u16| get(&serve(vec![(code, String::new(), vec![])]).0, WAIT, Reach::Anywhere).unwrap_err();
        assert_eq!([503, 429, 404, 403].map(status), [Lost::Busy, Lost::Busy, Lost::Refused, Lost::Refused]);
        let (base, _asked) = serve(vec![(200, String::new(), vec![b'a'; MOST as usize + 1])]);
        assert_eq!(get(&base, WAIT, Reach::Anywhere).unwrap_err(), Lost::Refused);
    }
}
