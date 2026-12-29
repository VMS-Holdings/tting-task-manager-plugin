//! What an AI can do here. Reading is free. Ending a process or slowing it down comes with a card for the person: the card names the
//! very processes, and when the number was given to another one meanwhile, nothing runs.
use crate::app::App;
use crate::history;
use crate::look::{self, Proc, Seen};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const EDIT: &str = "edit_process";
const ACTIONS: [&str; 4] = ["end", "force_end", "slow_down", "full_speed"];
/// Rows of a card.
const NAMED: usize = 10;

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// `outside`: for an assistant that runs without the app, which can only read the kept past.
pub fn list(outside: bool) -> Vec<Value> {
    let tool = |name: &str, about: &str, props: Value, need: &[&str]| {
        json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false }, "annotations": { "readOnlyHint": name != EDIT, "destructiveHint": name == EDIT } })
    };
    let mut edit = tool(
        EDIT,
        "Ends processes or changes how fast they run. The user approves it on a card.\n- `end`: asks them to close, so they can save first. On Windows only programs with a window hear it.\n- `force_end`: ends them at once. What was not saved is lost. Use it only after `end` left them running.\n- `slow_down`: they get CPU only when nothing else needs it. On Linux this lasts until the program is started again.\n- `full_speed`: takes `slow_down` back.",
        json!({ "action": { "type": "string", "enum": ACTIONS }, "pids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 100, "description": "Process ids, from `process_list`. For an app, its `main_pids`." },
            "children": { "type": "boolean", "description": "`end` and `force_end`: also what these processes started." } }),
        &["action", "pids"],
    );
    edit["ask"] = json!(true);
    let all = vec![
        tool("process_list", "What runs on this computer now and what it uses. CPU is in percent of the whole computer (100 = every core busy), memory in MB, disk in KB a second.",
            json!({ "by": { "type": "string", "enum": ["app", "process"], "description": "app (default): the processes of one app together. process: each on its own." }, "sort": { "type": "string", "enum": ["cpu", "memory", "disk"], "description": "cpu when left out." },
                "query": { "type": "string", "description": "Letters in the name, path or command, or a process id." }, "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "20 when left out." } }), &[]),
        tool("process_system", "The computer now: CPU, memory, swap, disks and network, how long it has been on, and which apps use the most.", json!({}), &[]),
        tool("process_history", "The past, kept once a minute while the app was open: how busy the computer was and which apps used the most. For why it was slow at some time, give `at`.",
            json!({ "range": { "type": "string", "enum": ["hour", "day", "week", "month"], "description": "How far back. day when left out." }, "at": { "type": "string", "description": "One time instead, in local time: `YYYY-MM-DD HH:MM`." } }), &[]),
        tool("process_ports", "Open network ports and the process behind each. Ports of other users' processes may be missing.", json!({ "port": { "type": "integer", "minimum": 1, "maximum": 65535, "description": "Only this port." }, "all": { "type": "boolean", "description": "Also connections, not only ports that wait for one." } }), &[]),
        tool("process_file_users", "Which processes hold a file, or a file in a folder, open: for `the file is in use by another program` or a disk that cannot be ejected.", json!({ "path": { "type": "string", "description": "The full path." } }), &["path"]),
        edit,
    ];
    all.into_iter().filter(|t| !outside || t["name"] == "process_history").collect()
}

const fn mb(v: u64) -> u64 {
    v / 1_048_576
}

fn round(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

struct Sum<'a> {
    name: &'a str,
    pids: Vec<u32>,
    main: Vec<u32>,
    cpu: f64,
    mem: u64,
    disk: u64,
    guarded: bool,
}

fn sums(seen: &Seen) -> Vec<Sum<'_>> {
    let of: HashMap<u32, &str> = seen.rows().map(|(p, _, g)| (p.pid, g.key.as_str())).collect();
    let mut by: HashMap<&str, Sum> = HashMap::new();
    for (p, u, g) in seen.rows() {
        let s = by.entry(&g.key).or_insert(Sum { name: &g.name, pids: vec![], main: vec![], cpu: 0.0, mem: 0, disk: 0, guarded: false });
        s.pids.push(p.pid);
        if p.parent.and_then(|x| of.get(&x)) != Some(&g.key.as_str()) {
            s.main.push(p.pid);
        }
        s.cpu += u.cpu.unwrap_or(0.0);
        s.mem += p.mem.unwrap_or(0);
        s.disk += u.read.unwrap_or(0) + u.written.unwrap_or(0);
        s.guarded |= p.guarded;
    }
    by.into_values().collect()
}

fn sort<T>(rows: &mut [T], by: &str, key: impl Fn(&T) -> (f64, u64, u64)) {
    rows.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        match by {
            "memory" => b.1.cmp(&a.1),
            "disk" => b.2.cmp(&a.2),
            _ => b.0.total_cmp(&a.0),
        }
    });
}

fn apps(seen: &Seen, by: &str, query: &str, limit: usize) -> (usize, Vec<Value>) {
    let mut rows: Vec<Sum> = sums(seen).into_iter().filter(|s| query.is_empty() || s.name.to_lowercase().contains(query) || s.pids.iter().any(|p| p.to_string() == query)).collect();
    sort(&mut rows, by, |s| (s.cpu, s.mem, s.disk));
    let n = rows.len();
    let one = |s: &Sum| json!({ "app": s.name, "processes": s.pids.len(), "main_pids": s.main.iter().take(20).collect::<Vec<_>>(), "cpu_percent": round(s.cpu), "memory_mb": mb(s.mem), "disk_kb_s": s.disk / 1024, "protected": s.guarded });
    (n, rows.iter().take(limit).map(one).collect())
}

fn processes(seen: &Seen, by: &str, query: &str, limit: usize) -> (usize, Vec<Value>) {
    let has = |p: &Proc| query.is_empty() || p.pid.to_string() == query || [Some(&p.name), p.path.as_ref(), Some(&p.cmd)].into_iter().flatten().any(|x| x.to_lowercase().contains(query));
    let mut rows: Vec<_> = seen.rows().filter(|x| has(x.0)).collect();
    sort(&mut rows, by, |(p, u, _)| (u.cpu.unwrap_or(0.0), p.mem.unwrap_or(0), u.read.unwrap_or(0) + u.written.unwrap_or(0)));
    let n = rows.len();
    let one = |(p, u, g): &(&Proc, &look::Use, &crate::group::Group)| {
        json!({ "pid": p.pid, "parent": p.parent, "name": p.name, "app": g.name, "path": p.path, "command": p.cmd, "user": p.user, "cpu_percent": u.cpu.map(round), "memory_mb": p.mem.map(mb),
            "disk_kb_s": u.read.zip(u.written).map(|(r, w)| (r + w) / 1024), "protected": p.guarded })
    };
    (n, rows.iter().take(limit).map(one).collect())
}

fn read(app: &App, name: &str, args: &Value) -> Out<(String, Value)> {
    match name {
        "process_history" => history::told(app, args),
        "process_list" => {
            let seen = look::look(app)?;
            let query = args["query"].as_str().unwrap_or_default().trim().to_lowercase();
            let (by, limit) = (args["sort"].as_str().unwrap_or("cpu"), args["limit"].as_u64().unwrap_or(20) as usize);
            let (n, rows) = if args["by"] == "process" { processes(&seen, by, &query, limit) } else { apps(&seen, by, &query, limit) };
            Ok((format!("{} of {n}. `protected` ones cannot be ended.", rows.len()), json!({ "rows": rows })))
        }
        "process_system" => {
            let seen = look::look(app)?;
            let mut v = seen.machine();
            // In the unit the screen shows, so that both say the same number.
            for k in ["mem_total", "mem_used", "swap_total", "swap_used"] {
                let bytes = v.as_object_mut().and_then(|o| o.remove(k)).and_then(|b| b.as_f64()).unwrap_or(0.0);
                v[format!("{k}_gb")] = json!(round(bytes / 1_073_741_824.0));
            }
            v["most_cpu"] = json!(apps(&seen, "cpu", "", 5).1);
            v["most_memory"] = json!(apps(&seen, "memory", "", 5).1);
            Ok(("CPU in percent, `volumes` in bytes, `flow` in bytes a second, `booted` in seconds since 1970.".into(), v))
        }
        "process_ports" => {
            let mut v = look::ports(app)?;
            if let Some(rows) = v["rows"].as_array_mut() {
                rows.retain(|r| (args["port"].is_null() || r["port"] == args["port"]) && (args["all"] == true || r["listening"] == true));
            }
            Ok((format!("{} ports", v["rows"].as_array().map_or(0, Vec::len)), v))
        }
        "process_file_users" => {
            let v = look::file_users(app, args)?;
            Ok((format!("{} processes hold it open. Those of other users cannot be seen.", v["rows"].as_array().map_or(0, Vec::len)), v))
        }
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

/// The processes one call is about, as they are now.
struct Plan {
    action: &'static str,
    children: bool,
    items: Vec<Proc>,
    below: usize,
    mem: u64,
}

fn plan(app: &App, args: &Value) -> Out<Plan> {
    let said = args["action"].as_str().unwrap_or_default();
    let action = ACTIONS.into_iter().find(|a| *a == said).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTIONS.join(", "))))?;
    let mut pids: Vec<u32> = args["pids"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()?.try_into().ok()).collect();
    pids.sort_unstable();
    pids.dedup();
    if pids.is_empty() {
        return Err(tell("`pids` needs at least one process id from `process_list`"));
    }
    let children = args["children"] == true && matches!(action, "end" | "force_end");
    let seen = look::look(app)?;
    let mut items = vec![];
    for pid in &pids {
        let (p, ..) = seen.find(*pid).ok_or_else(|| tell(format!("No process has the id {pid}. Look again with `process_list`.")))?;
        if p.guarded {
            return Err(tell(format!("{} ({pid}) is protected: the computer or this app would stop without it. Tell the user it cannot be done here.", p.name)));
        }
        items.push(p.clone());
    }
    let mut all = pids.clone();
    let mut i = 0;
    while children && i < all.len() {
        let up = all[i];
        all.extend(seen.now.items.iter().filter(|p| p.parent == Some(up) && !p.guarded && !all.contains(&p.pid)).map(|p| p.pid).collect::<Vec<_>>());
        i += 1;
    }
    let mem = seen.now.items.iter().filter(|p| all.contains(&p.pid)).filter_map(|p| p.mem).sum();
    Ok(Plan { action, children, below: all.len() - pids.len(), items, mem })
}

impl Plan {
    /// Not of what changes by itself, such as memory.
    fn stamp(&self) -> Value {
        let mut h = DefaultHasher::new();
        (self.action, self.children).hash(&mut h);
        self.items.iter().for_each(|p| (p.pid, p.started).hash(&mut h));
        json!(format!("{:x}", h.finish()))
    }

    fn run(&self, app: &App) -> Out<(String, Value)> {
        let targets: Vec<Value> = self.items.iter().map(|p| json!({ "pid": p.pid, "started": p.started })).collect();
        if matches!(self.action, "slow_down" | "full_speed") {
            let v = look::asked(app, "process.slow", json!({ "targets": targets, "on": self.action == "slow_down" })).map_err(say)?;
            return Ok((format!("Changed {} of {}.", v["changed"], targets.len()), v));
        }
        let v = look::asked(app, "process.end", json!({ "targets": targets, "children": self.children, "force": self.action == "force_end" })).map_err(say)?;
        let rows = v["items"].as_array().cloned().unwrap_or_default();
        let n = |outcome: &str| rows.iter().filter(|r| r["outcome"] == outcome).count();
        let mut said = format!("{} ended.", n("ended") + n("gone"));
        for (outcome, text) in [
            ("running", "still running: they may be asking the user to save, or need `force_end`"),
            ("denied", "belong to the system or another user"),
            ("changed", "skipped, because their id belongs to another process now"),
            ("guarded", "protected and left alone"),
        ] {
            if n(outcome) > 0 {
                said += &format!(" {} {text}.", n(outcome));
            }
        }
        Ok((said, v))
    }
}

fn say(e: Fault) -> Fault {
    match e.1.as_str() {
        "error.no_permission" => tell("The user turned this permission of the plugin off."),
        _ => e,
    }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if !list(outside).iter().any(|t| t["name"] == name) {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let (summary, result) = if name == EDIT {
        let p = plan(app, args)?;
        if stamp != Some(&p.stamp()) {
            return Err(tell("What the user approved is not what runs now. Look again with `process_list` and ask again."));
        }
        p.run(app)?
    } else {
        read(app, name, args).map_err(|e| if e.1.starts_with("error.") { tell(app.env().texts.t("en", &e.1, &[])) } else { e })?
    };
    Ok(json!({ "summary": summary, "result": result }))
}

pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("{name} needs no approval")));
    }
    let p = plan(app, args)?;
    let texts = app.env().texts;
    let t = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let mut rows: Vec<Value> = p.items.iter().take(NAMED).map(|x| json!({ "label": format!("{} ({})", x.name, x.pid), "value": x.path.clone().unwrap_or_else(|| x.cmd.clone()) })).collect();
    if p.items.len() > NAMED {
        rows.push(json!({ "label": t("card.more", &[]), "value": (p.items.len() - NAMED).to_string() }));
    }
    if p.below > 0 {
        rows.push(json!({ "label": t("card.below", &[]), "value": p.below.to_string() }));
    }
    if matches!(p.action, "end" | "force_end") {
        rows.insert(rows.len(), json!({ "label": t("card.memory", &[]), "value": format!("{} MB", mb(p.mem)) }));
    }
    let note = format!("card.note_{}", p.action);
    rows.truncate(11);
    rows.push(json!({ "label": t("card.note", &[]), "value": t(&note, &[]) }));
    Ok(json!({ "title": t(&format!("card.{}", p.action), &[]), "rows": rows, "stamp": p.stamp() }))
}
