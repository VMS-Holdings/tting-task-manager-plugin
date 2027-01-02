//! Reading an address a person gave, or a page they gave named. Only the open internet: every name is looked up here, checked, and
//! connected to by the address that was checked, again at every redirect.
use crate::rpc::{Out, user};
use crate::rules;
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

pub const WAIT: Duration = Duration::from_secs(15);
const AGENT: &str = "Mozilla/5.0 (compatible; content-calendar/1.0; feed reader)";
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

pub fn is_public(ip: IpAddr) -> bool {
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

#[derive(Debug)]
pub struct Page {
    /// Where the redirects ended.
    pub url: String,
    pub charset: String,
    pub body: Vec<u8>,
}

/// Redirects are followed here, so that each address is checked like the first one.
pub fn get(url: &str, most: u64, wait: Duration, reach: Reach) -> Out<Page> {
    let until = Instant::now() + wait;
    let mut url = url.trim().to_string();
    if !rules::is_address(&url) {
        return Err(user("error.address"));
    }
    for _ in 0..=REDIRECTS {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || !rules::is_address(&url) {
            break;
        }
        let reply = ask(&url, left, reach)?;
        let Some(to) = reply.header("location").filter(|_| (300..400).contains(&reply.status())) else {
            return read(reply, most);
        };
        url = url::Url::parse(&url).and_then(|u| u.join(to)).map(String::from).unwrap_or_default();
    }
    Err(user("error.network"))
}

fn ask(url: &str, wait: Duration, reach: Reach) -> Out<ureq::Response> {
    let agent = ureq::AgentBuilder::new().timeout_connect(wait.min(Duration::from_secs(8))).timeout(wait).redirects(0).user_agent(AGENT);
    let agent = match reach {
        Reach::Public => agent.resolver(public_only),
        #[cfg(test)]
        Reach::Anywhere => agent,
    };
    agent.build().get(url).call().map_err(|e| {
        // An address can hold what opens it, so only the kind is logged.
        match &e {
            ureq::Error::Status(code, _) => eprintln!("net: HTTP {code}"),
            ureq::Error::Transport(t) => eprintln!("net: {:?}", t.kind()),
        }
        user(if e.to_string().contains(NOT_PUBLIC) { "error.private_address" } else { "error.network" })
    })
}

fn read(reply: ureq::Response, most: u64) -> Out<Page> {
    let said = reply.header("content-type").and_then(|h| h.split_once("charset="));
    let charset = said.map(|c| c.1.split(';').next().unwrap_or_default().trim_matches(['"', ' ']).to_string()).unwrap_or_default();
    let url = reply.get_url().to_string();
    let mut body = vec![];
    reply.into_reader().take(most + 1).read_to_end(&mut body).map_err(|_| user("error.network"))?;
    if body.len() as u64 > most { Err(user("error.network")) } else { Ok(Page { url, charset, body }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_out_of_private_networks() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "255.255.255.255", "224.0.0.1", "198.18.0.1", "::1", "::", "fe80::1", "fc00::1", "fd12::1", "::ffff:127.0.0.1", "::ffff:8.8.8.8", "::127.0.0.1", "64:ff9b::a00:1", "2002:7f00:1::", "2001::1", "2001:db8::1", "ff02::1"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn refuses_addresses_of_this_computer_and_other_schemes() {
        let ask = |url: &str| get(url, 100, WAIT, Reach::Public).unwrap_err().1;
        for url in ["http://127.0.0.1:1/a", "http://localhost:1/a", "http://[::1]:1/", "http://2130706433/", "http://0x7f.1/", "http://[::ffff:10.0.0.1]/"] {
            assert_eq!(ask(url), "error.private_address", "{url}");
        }
        for url in ["file:///etc/passwd", "ftp://example.com/a", "example.com", "http://", "javascript:alert(1)"] {
            assert_eq!(ask(url), "error.address", "{url}");
        }
    }
}
