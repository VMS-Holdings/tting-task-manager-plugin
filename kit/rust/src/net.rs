//! Which addresses a plugin may read for somebody else. An address from a person, a page, a file or a model could lead to this
//! computer or to a machine beside it. [`public_only`] as the resolver of the HTTP client keeps it on the open internet, also at every
//! redirect: `ureq::AgentBuilder::new().resolver(plugin_kit::net::public_only)`.
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};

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

/// Whether the address is on the open internet: not this computer, its network, or a reserved range.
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

/// Looks up `host:port`. Every address of the name has to be public, not only the one that would be used; otherwise the error is
/// `PermissionDenied`.
pub fn public_only(netloc: &str) -> io::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
    if found.is_empty() || found.iter().any(|a| !is_public(a.ip())) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "not a public address"));
    }
    Ok(found)
}
