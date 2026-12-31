//! Reading an address. Only the open internet: every name is looked up here, checked, and connected to by the address that was
//! checked, again at every redirect.
use plugin_kit::rpc::{Fault, user};
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

pub const WAIT: Duration = Duration::from_secs(15);
const MOST: u64 = 3 * 1024 * 1024;
const AGENT: &str = "Mozilla/5.0 (compatible; video-scripts/1.0; page reader)";
const REDIRECTS: usize = 5;
const NOT_PUBLIC: &str = "not a public address";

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

fn public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || o[0] == 0
        || o[0] >= 240
        || (o[0] == 100 && (64..128).contains(&o[1]))
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && matches!(o[1], 18 | 19)))
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let [.., a, b, c, d] = v6.octets();
                return public_v4(Ipv4Addr::new(a, b, c, d));
            }
            // The global range alone, without the parts that carry an IPv4 address. Mapped addresses are outside it.
            (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8)) && (s[0] & 0xfff0) != 0x3ff0
        }
    }
}

/// All addresses of a name must be public, not only the one that would be used.
fn public_only(name: &str) -> io::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = name.to_socket_addrs()?.collect();
    if found.is_empty() || found.iter().any(|a| !is_public(a.ip())) {
        return Err(io::Error::other(NOT_PUBLIC));
    }
    Ok(found)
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
    agent.build().get(url).call().map_err(|e| {
        let said = e.to_string();
        eprintln!("net: {said}");
        match e {
            _ if said.contains(NOT_PUBLIC) => Lost::Private,
            ureq::Error::Status(code, _) if code < 500 && code != 429 => Lost::Refused,
            _ => Lost::Busy,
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
    fn stays_out_of_private_networks() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "255.255.255.255", "224.0.0.1", "198.18.0.1", "::1", "::", "fe80::1", "fc00::1", "::ffff:127.0.0.1", "::ffff:8.8.8.8", "::127.0.0.1", "64:ff9b::a00:1", "2002:7f00:1::", "2001::1", "2001:db8::1", "ff02::1"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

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
