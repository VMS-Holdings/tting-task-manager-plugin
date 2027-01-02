//! Signs of automated attacks in a web server's access log (common or combined format). Rules only: nothing is kept or sent.
use crate::rpc::{Rpc, user};
use serde_json::json;
use std::collections::{HashMap, HashSet};

pub const TEXT_TOP: usize = 4_000_000;
const SHOWN: usize = 50;
const PROBES: [&str; 12] =
    ["/.env", "/.git/", "/wp-login.php", "/xmlrpc.php", "/phpmyadmin", "/.aws/", "/actuator", "/cgi-bin/", "/vendor/phpunit", "/server-status", "/.ssh/", "/admin.php"];
const PAYLOADS: [&str; 10] = ["../", "%2e%2e", "union+select", "union%20select", "<script", "%3cscript", "/etc/passwd", "${jndi:", "sleep(", "%27%20or%20"];
const SCANNERS: [&str; 11] = ["bbot", "sqlmap", "nuclei", "nikto", "gobuster", "ffuf", "feroxbuster", "dirbuster", "wpscan", "masscan", "zgrab"];
/// Different addresses answered with 4xx before it looks like guessing.
const GUESSES: usize = 20;
const PER_MINUTE: usize = 120;

#[derive(Default)]
struct Visitor<'a> {
    requests: usize,
    missing: HashSet<&'a str>,
    minutes: HashMap<&'a str, usize>,
    probes: HashSet<&'a str>,
    payloads: usize,
    scanner: Option<&'static str>,
}

struct Line<'a> {
    ip: &'a str,
    minute: &'a str,
    path: &'a str,
    status: u16,
    agent: &'a str,
}

fn line(l: &str) -> Option<Line<'_>> {
    let ip = l.split_whitespace().next()?;
    let time = l.split_once('[')?.1.split_once(']')?.0;
    let mut quoted = l.split('"');
    let request = quoted.nth(1)?;
    let status = quoted.next()?.split_whitespace().next()?.parse().ok()?;
    let path = request.split_whitespace().nth(1).unwrap_or(request);
    Some(Line { ip, minute: time.get(..17).unwrap_or(time), path, status, agent: quoted.nth(2).unwrap_or_default() })
}

pub fn check(text: &str) -> Rpc {
    if text.len() > TEXT_TOP {
        return Err(user("error.log_too_long"));
    }
    let mut visitors: HashMap<&str, Visitor> = HashMap::new();
    let mut read = 0;
    for l in text.lines().filter_map(line) {
        read += 1;
        let v = visitors.entry(l.ip).or_default();
        let (path, agent) = (l.path.to_lowercase(), l.agent.to_lowercase());
        v.requests += 1;
        *v.minutes.entry(l.minute).or_default() += 1;
        if (400..500).contains(&l.status) {
            v.missing.insert(l.path);
        }
        if PROBES.iter().any(|p| path.contains(p)) {
            v.probes.insert(l.path);
        }
        v.payloads += usize::from(PAYLOADS.iter().any(|p| path.contains(p)));
        v.scanner = v.scanner.or_else(|| SCANNERS.into_iter().find(|s| agent.contains(s)));
    }
    if read == 0 {
        return Err(user("error.not_a_log"));
    }
    let mut rows: Vec<_> = visitors
        .iter()
        .filter_map(|(ip, v)| {
            let peak = v.minutes.values().copied().max().unwrap_or(0);
            let mut signs = Vec::new();
            let mut sign = |on: bool, kind: &str, n: usize| if on { signs.push(json!({ "kind": kind, "n": n })) };
            sign(v.payloads > 0, "payload", v.payloads);
            sign(v.scanner.is_some(), "scanner", 1);
            sign(!v.probes.is_empty(), "probe", v.probes.len());
            sign(v.missing.len() >= GUESSES, "guess", v.missing.len());
            sign(peak >= PER_MINUTE, "burst", peak);
            (!signs.is_empty()).then(|| (signs.len(), v.requests, json!({ "ip": ip, "requests": v.requests, "signs": signs, "scanner": v.scanner })))
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse((r.0, r.1)));
    let suspects = rows.len();
    Ok(json!({ "lines": read, "visitors": visitors.len(), "suspects": suspects, "rows": rows.into_iter().take(SHOWN).map(|r| r.2).collect::<Vec<_>>() }))
}
