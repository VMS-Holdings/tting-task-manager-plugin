//! What runs now, read through the app. The app tells what a process has used since it started, so what it uses now is the
//! difference between two reads.
use crate::app::App;
use crate::group::{Group, groups};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, lock, user};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Reads further apart than this say what was used on average, not now.
const RECENT_MS: u64 = 15_000;
/// Reads closer together than this say little: the time a process used is counted in steps. It happens right after ending one.
const APART_MS: u64 = 500;
const FIRST_LOOK: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Proc {
    pub pid: u32,
    pub parent: Option<u32>,
    pub started: u64,
    pub name: String,
    pub path: Option<String>,
    pub cwd: Option<String>,
    pub cmd: String,
    pub user: Option<String>,
    pub mine: bool,
    pub cpu_ms: Option<u64>,
    pub mem: Option<u64>,
    pub read: Option<u64>,
    pub written: Option<u64>,
    pub guarded: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub os: String,
    pub cpu_name: String,
    pub booted: u64,
    pub cores: Vec<f64>,
    pub mem_total: u64,
    pub mem_used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub volumes: Value,
    pub disk_read: u64,
    pub disk_written: u64,
    pub net_in: u64,
    pub net_out: u64,
}

impl Machine {
    pub fn cpu(&self) -> f64 {
        self.cores.iter().sum::<f64>() / self.cores.len().max(1) as f64
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    /// Milliseconds since 1970.
    pub at: u64,
    pub machine: Machine,
    pub items: Vec<Proc>,
}

/// Bytes a second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Flow {
    pub disk_read: u64,
    pub disk_written: u64,
    pub net_in: u64,
    pub net_out: u64,
}

/// CPU in percent of the whole computer, disk in bytes a second. `None`: not allowed to know.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Use {
    pub cpu: Option<f64>,
    pub read: Option<u64>,
    pub written: Option<u64>,
}

/// One read and what was used since the one before it.
#[derive(Default)]
pub struct Seen {
    /// What `now` was compared with.
    pub before: Snapshot,
    pub now: Snapshot,
    pub uses: Vec<Use>,
    pub groups: Vec<Group>,
    pub flow: Flow,
}

fn rate(now: u64, before: u64, ms: u64) -> u64 {
    (now.saturating_sub(before) as f64 * 1000.0 / ms.max(1) as f64) as u64
}

impl Seen {
    pub fn between(before: &Snapshot, now: Snapshot) -> Self {
        let ms = now.at.saturating_sub(before.at).max(1);
        let old: HashMap<(u32, u64), &Proc> = before.items.iter().map(|p| ((p.pid, p.started), p)).collect();
        let cores = now.machine.cores.len().max(1) as f64;
        let uses = now
            .items
            .iter()
            .map(|p| {
                let was = old.get(&(p.pid, p.started));
                // Not seen before, though it ran already: when it used what it used is unknown.
                let late = was.is_none() && p.started * 1000 + 2000 < before.at;
                let past = |v: u64, w: Option<u64>| if late { v } else { w.unwrap_or(0) };
                let since = |v: Option<u64>, w: Option<u64>| v.map(|v| rate(v, past(v, w), ms));
                let cpu = p.cpu_ms.map(|v| {
                    let used = v.saturating_sub(past(v, was.and_then(|w| w.cpu_ms))) as f64;
                    (used * 100.0 / ms as f64 / cores).clamp(0.0, 100.0)
                });
                Use { cpu, read: since(p.read, was.and_then(|w| w.read)), written: since(p.written, was.and_then(|w| w.written)) }
            })
            .collect();
        let (a, b) = (&before.machine, &now.machine);
        let flow = Flow {
            disk_read: rate(b.disk_read, a.disk_read, ms),
            disk_written: rate(b.disk_written, a.disk_written, ms),
            net_in: rate(b.net_in, a.net_in, ms),
            net_out: rate(b.net_out, a.net_out, ms),
        };
        Seen { groups: groups(&now.items), uses, flow, before: before.clone(), now }
    }

    pub fn find(&self, pid: u32) -> Option<(&Proc, &Use, &Group)> {
        let i = self.now.items.iter().position(|p| p.pid == pid)?;
        Some((&self.now.items[i], &self.uses[i], &self.groups[i]))
    }

    pub fn rows(&self) -> impl Iterator<Item = (&Proc, &Use, &Group)> {
        self.now.items.iter().zip(&self.uses).zip(&self.groups).map(|((p, u), g)| (p, u, g))
    }

    pub fn machine(&self) -> Value {
        let m = &self.now.machine;
        json!({
            "os": m.os, "cpu_name": m.cpu_name, "booted": m.booted, "cpu": m.cpu(), "cores": m.cores, "mem_total": m.mem_total, "mem_used": m.mem_used,
            "swap_total": m.swap_total, "swap_used": m.swap_used, "volumes": m.volumes, "flow": self.flow,
        })
    }
}

/// What the app answered, as a message for a person.
pub fn asked(app: &App, method: &str, args: Value) -> Rpc {
    app.host.call(method, args).map_err(|e| {
        eprintln!("{method}: {e}");
        if e.contains("turned off") {
            user("error.no_permission")
        } else {
            Fault(USER_ERROR, e)
        }
    })
}

pub fn read(app: &App) -> Out<Snapshot> {
    let v = asked(app, "process.list", json!({}))?;
    serde_json::from_value(v).map_err(|e| {
        eprintln!("process.list: {e}");
        user("error.failed")
    })
}

/// What runs now. The first look waits a second to have something to compare with.
pub fn look(app: &App) -> Out<Arc<Seen>> {
    let mut last = lock(&app.seen);
    let mut now = read(app)?;
    if last.as_ref().is_some_and(|l| l.now.at == now.at) {
        return Ok(last.clone().expect("just seen"));
    }
    let before = match last.take() {
        Some(l) if now.at.saturating_sub(l.now.at) < APART_MS => l.before.clone(),
        Some(l) if now.at.saturating_sub(l.now.at) < RECENT_MS => l.now.clone(),
        _ => {
            std::thread::sleep(FIRST_LOOK);
            std::mem::replace(&mut now, read(app)?)
        }
    };
    let seen = Arc::new(Seen::between(&before, now));
    app.count_cpu(seen.now.machine.cpu(), seen.now.at.saturating_sub(before.at));
    *last = Some(seen.clone());
    Ok(seen)
}

/// Every process for the screen.
pub fn list(app: &App) -> Rpc {
    let seen = look(app)?;
    let rows: Vec<Value> = seen
        .rows()
        .map(|(p, u, g)| {
            json!({
                "pid": p.pid, "parent": p.parent, "started": p.started, "name": p.name, "path": p.path, "cmd": p.cmd, "user": p.user, "mine": p.mine, "guarded": p.guarded,
                "cpu": u.cpu, "mem": p.mem, "read": u.read, "written": u.written, "app": g.key, "app_name": g.name,
            })
        })
        .collect();
    Ok(json!({ "at": seen.now.at, "machine": seen.machine(), "rows": rows }))
}

/// What the list leaves out: it takes a question for this one process.
pub fn detail(app: &App, args: &Value) -> Rpc {
    let pid = args["pid"].as_u64().unwrap_or_default() as u32;
    let seen = look(app)?;
    let (p, ..) = seen.find(pid).filter(|x| args["started"].is_null() || args["started"] == x.0.started).ok_or(user("error.gone"))?;
    let mut v = asked(app, "process.detail", json!({ "pid": pid, "started": p.started })).unwrap_or(json!({ "slow": null, "slow_sticks": false }));
    v["cwd"] = json!(p.cwd);
    let ports: Option<Vec<Value>> = asked(app, "process.ports", json!({})).ok().map(|all| all["items"].as_array().into_iter().flatten().filter(|x| x["pid"] == pid).cloned().collect());
    // The system hides the ports of other users' processes: none found does not mean none open.
    v["ports"] = json!(ports.filter(|all| p.mine || !all.is_empty()));
    Ok(v)
}

pub fn ports(app: &App) -> Rpc {
    let all = asked(app, "process.ports", json!({}))?;
    let seen = look(app)?;
    let rows: Vec<Value> = all["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let mut x = x.clone();
            if let Some((p, _, g)) = x["pid"].as_u64().and_then(|n| seen.find(n as u32)) {
                x["name"] = json!(p.name);
                x["app_name"] = json!(g.name);
                x["started"] = json!(p.started);
                x["guarded"] = json!(p.guarded);
            }
            x
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

/// A path as people paste it: with quotes around it, or from the home folder.
pub fn whole_path(typed: &str, home: Option<&str>) -> Option<String> {
    let p = typed.trim().trim_matches(['"', '\'']).trim();
    let p = match (p.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => format!("{home}{rest}"),
        _ => p.to_string(),
    };
    let b = p.as_bytes();
    let drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    (p.starts_with('/') || p.starts_with("\\\\") || drive).then_some(p)
}

pub fn file_users(app: &App, args: &Value) -> Rpc {
    let home = ["HOME", "USERPROFILE"].iter().find_map(|k| std::env::var(k).ok());
    let path = whole_path(args["path"].as_str().unwrap_or_default(), home.as_deref()).ok_or(user("error.path_full"))?;
    let found = app.host.call("process.holders", json!({ "path": path })).map_err(|e| {
        eprintln!("process.holders: {e}");
        user(if e.contains(&path) { "error.path_missing" } else { "error.failed" })
    })?;
    let seen = look(app)?;
    let rows: Vec<Value> = found["pids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| seen.find(n.as_u64()? as u32))
        .map(|(p, _, g)| json!({ "pid": p.pid, "started": p.started, "name": p.name, "app_name": g.name, "path": p.path, "guarded": p.guarded }))
        .collect();
    Ok(json!({ "path": path, "rows": rows }))
}
