//! The scanner. BBOT (https://github.com/blacklanternsecurity/bbot, AGPL-3.0) is a separate program the person installs;
//! this file only builds its command line and reads its JSON events.
use crate::rpc::{Out, user};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub const PASSIVE: &str = "passive";
pub const WEB: &str = "web";
const EVENTS: [&str; 4] = ["FINDING", "SCAN", "DNS_NAME", "URL"];
/// They ask cloud and login services about the name, hosts the person did not confirm.
const ELSEWHERE: [&str; 6] = ["oauth", "bucket_amazon", "bucket_digitalocean", "bucket_firebase", "bucket_google", "bucket_microsoft"];
/// Addresses kept of one scan.
const SEEN_TOP: usize = 300;
const DETAIL_TOP: usize = 600;

pub const SEVERITIES: [&str; 5] = ["info", "low", "medium", "high", "critical"];

/// A domain, an address or a web address, in one spelling. Ranges and wildcards would reach hosts nobody confirmed.
pub fn target(text: &str) -> Out<String> {
    let bad = || user("error.bad_target");
    let text = text.trim();
    let (scheme, rest) = match text.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => (Some(s.to_ascii_lowercase()), r),
        Some(_) => return Err(bad()),
        None => (None, text),
    };
    let (host_port, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    if scheme.is_none() && !path.is_empty() {
        return Err(bad());
    }
    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h, Some(p.parse::<u16>().map_err(|_| bad())?)),
        None => (host_port, None),
    };
    let host = host.trim_end_matches('.').to_lowercase();
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-');
    let all_digits = host.chars().all(|c| c.is_ascii_digit() || c == '.');
    let named = host == "localhost" || (host.contains('.') && host.len() <= 253 && host.split('.').all(label));
    if !named || (all_digits && host.parse::<std::net::Ipv4Addr>().is_err()) || !path.chars().all(|c| c.is_ascii_graphic() && !"\"'<>\\`".contains(c)) {
        return Err(bad());
    }
    let port = port.map_or(String::new(), |p| format!(":{p}"));
    Ok(match scheme {
        Some(s) => format!("{s}://{host}{port}/{path}"),
        None => format!("{host}{port}"),
    })
}

pub fn host_of(target: &str) -> &str {
    let rest = target.split_once("://").map_or(target, |(_, r)| r);
    rest.split(['/', ':']).next().unwrap_or(rest)
}

/// Public sources know domains, not addresses or this computer.
pub fn has_public_records(target: &str) -> bool {
    let host = host_of(target);
    host != "localhost" && host.parse::<std::net::Ipv4Addr>().is_err()
}

/// No level sends attack payloads: `loud` and `invasive` modules stay out, and the web check stays on the host itself.
pub fn args(target: &str, level: &str, out: &Path, name: &str) -> Vec<String> {
    let of = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut a = if level == PASSIVE {
        [of(&["-t", host_of(target)]), of(&["-p", "subdomain-enum", "-rf", "passive"])].concat()
    } else {
        [of(&["-t", target]), of(&["-p", "web", "-ef", "loud", "invasive", "--strict-scope", "-em"]), of(&ELSEWHERE)].concat()
    };
    a.extend(of(&["-y", "--no-color", "--json", "--ignore-failed-deps", "-n", name, "-o", &out.to_string_lossy(), "--event-types"]));
    a.extend(of(&EVENTS));
    a
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub key: String,
    pub name: String,
    pub severity: usize,
    pub confidence: String,
    pub detail: String,
    pub url: String,
    pub module: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub found: Vec<Found>,
    pub names: Vec<String>,
}

/// BBOT exits with 0 when it stopped before scanning, and says FINISHED of a site that never answered: neither may look clean.
pub fn read(level: &str, stdout: &str, stderr: &str) -> Out<Report> {
    let events: Vec<Value> = stdout.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let finished = events.iter().any(|e| e["type"] == "SCAN" && e["data_json"]["status"] == "FINISHED");
    if !finished {
        let setup = ["Error loading module", "sudo password", "No module named", "Failed to install"].iter().any(|m| stderr.contains(m));
        return Err(user(if setup { "error.setup" } else { "error.unfinished" }));
    }
    let mut found: Vec<Found> = Vec::new();
    for f in events.iter().filter(|e| e["type"] == "FINDING").map(finding) {
        if found.iter().all(|x| x.key != f.key) {
            found.push(f);
        }
    }
    let here = |kind: &str| events.iter().filter(move |e| e["type"] == kind && e["scope_distance"].as_i64().unwrap_or(0) == 0).collect::<Vec<_>>();
    let broken = |e: &Value| e["tags"].as_array().into_iter().flatten().any(|t| t.as_str().is_some_and(|t| t.starts_with("status-5")));
    if level == WEB && here("URL").iter().all(|e| broken(e)) {
        return Err(user("error.unreachable"));
    }
    let names: BTreeSet<&str> = here("DNS_NAME").iter().filter_map(|e| e["data"].as_str()).collect();
    Ok(Report { found, names: names.into_iter().take(SEEN_TOP).map(String::from).collect() })
}

fn finding(e: &Value) -> Found {
    let d = &e["data_json"];
    let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    let severity = text("severity").to_lowercase();
    let (name, module) = (masked(&text("name")), e["module"].as_str().unwrap_or_default().to_string());
    let url = if text("url").is_empty() { text("host") } else { bare(&text("url")) };
    Found {
        key: format!("{module}|{name}|{url}"),
        severity: SEVERITIES.iter().position(|s| *s == severity).unwrap_or(0),
        confidence: text("confidence").to_lowercase(),
        detail: masked(&text("description")).chars().take(DETAIL_TOP).collect(),
        name,
        url,
        module,
    }
}

/// A query can carry a token.
fn bare(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or(url).to_string()
}

/// BBOT prints the secrets it finds. They are never kept: whoever fixes the site can see them there.
pub fn masked(text: &str) -> String {
    let mut out = text.to_string();
    for label in ["Secret: [", "Product: [", "Details: ["] {
        let mut from = 0;
        while let Some(at) = out[from..].find(label).map(|n| from + n + label.len()) {
            let end = if label == "Details: [" { out.trim_end_matches(']').len() } else { out[at..].find(']').map_or(out.len(), |n| at + n) };
            out.replace_range(at..end, "•••");
            from = at;
        }
    }
    let secret = |w: &str| {
        let core = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        core.len() >= 20 && !core.contains("://") && core.chars().any(|c| c.is_ascii_digit()) && core.chars().any(|c| c.is_ascii_alphabetic()) && !core.contains('/')
    };
    out.split(' ').map(|w| if secret(w) { "•••".to_string() } else if w.contains("://") { bare(w) } else { w.to_string() }).collect::<Vec<_>>().join(" ")
}
