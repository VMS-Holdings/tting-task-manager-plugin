//! The ports a person can choose from.
use std::sync::LazyLock;

/// A line of `ports.txt`: `code|name|Korean names`, by UN/LOCODE. The first Korean name is the one shown.
pub struct Port {
    pub code: &'static str,
    pub name: &'static str,
    ko: &'static str,
}

pub static PORTS: LazyLock<Vec<Port>> = LazyLock::new(|| {
    include_str!("ports.txt")
        .lines()
        .filter_map(|l| {
            let mut p = l.split('|');
            Some(Port { code: p.next()?, name: p.next()?, ko: p.next()? })
        })
        .collect()
});

/// Lower case without accents of the kind port names have, spaces and signs.
fn plain(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Port {
    pub fn label(&self, lang: &str) -> &'static str {
        if lang == "ko" && !self.ko.is_empty() { self.ko.split(',').next().unwrap_or(self.name) } else { self.name }
    }

    fn names(&self) -> impl Iterator<Item = String> {
        std::iter::once(self.name).chain(self.ko.split(',')).filter(|n| !n.is_empty()).map(plain)
    }
}

pub fn by_code(code: &str) -> Option<&'static Port> {
    PORTS.iter().find(|p| p.code.eq_ignore_ascii_case(code))
}

/// The one port `text` names: a code, `KR PUS`, a name or a Korean name with or without the word for port.
pub fn exact(text: &str) -> Option<&'static Port> {
    let want = plain(text);
    if want.is_empty() {
        return None;
    }
    PORTS
        .iter()
        .find(|p| plain(p.code) == want)
        .or_else(|| PORTS.iter().find(|p| p.names().any(|n| n == want || want.strip_suffix('항') == Some(&n))))
}

/// Ports whose name or code holds `q`, those that begin with it first.
pub fn find(q: &str, country: &str) -> Vec<&'static Port> {
    let want = plain(q);
    let mut out: Vec<(u8, &Port)> = PORTS
        .iter()
        .filter(|p| country.is_empty() || p.code.starts_with(country))
        .filter_map(|p| {
            let code = plain(p.code);
            if code == want || p.names().any(|n| n == want) {
                Some((0, p))
            } else if code.starts_with(&want) || p.names().any(|n| n.starts_with(&want)) {
                Some((1, p))
            } else {
                p.names().any(|n| n.contains(&want)).then_some((2, p))
            }
        })
        .collect();
    out.sort_by_key(|(rank, p)| (*rank, p.name));
    out.into_iter().map(|(_, p)| p).collect()
}

/// How a stored port reads in `lang`.
pub fn label(code: Option<&str>, name: &str, lang: &str) -> String {
    code.and_then(by_code).map_or(name, |p| p.label(lang)).to_string()
}
