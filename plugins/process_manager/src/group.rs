//! Which processes belong to one app. A browser runs dozens; people know it by one name.
use crate::look::Proc;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: String,
    pub name: String,
}

/// Folders many programs share: being in the same one does not make two programs one app.
const SHARED: [&str; 10] = ["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/usr/lib", "/usr/libexec", "/usr/local/bin", "/usr/local/sbin", "/opt/homebrew/bin", "/snap/bin"];
/// The system's own: everything in them is a program for itself.
const SYSTEM: [&str; 2] = ["/system/library", "c:/windows"];

/// One group for each process, in the same order.
pub fn groups(items: &[Proc]) -> Vec<Group> {
    let at: HashMap<u32, usize> = items.iter().enumerate().map(|(i, p)| (p.pid, i)).collect();
    items.iter().map(|p| bundle(p).unwrap_or_else(|| program(top(items, &at, p)))).collect()
}

/// macOS: the outermost `.app` the program lives in. Helpers are apps inside the app.
fn bundle(p: &Proc) -> Option<Group> {
    let path = p.path.as_deref()?;
    let end = path.find(".app/")?;
    let key = &path[..end + 4];
    Some(Group { key: key.into(), name: path[..end].rsplit('/').next()?.into() })
}

/// The program that started this one, as long as both live in one installed folder.
fn top<'a>(items: &'a [Proc], at: &HashMap<u32, usize>, p: &'a Proc) -> &'a Proc {
    let mut now = p;
    for _ in 0..16 {
        let Some(up) = now.parent.and_then(|x| at.get(&x)).map(|i| &items[*i]) else { break };
        // A parent that started later only got the number of the real one.
        if up.started > now.started || !same_folder(up, now) {
            break;
        }
        now = up;
    }
    now
}

fn same_folder(up: &Proc, p: &Proc) -> bool {
    let (Some(up), Some(path)) = (folder(up), p.path.as_deref()) else { return false };
    let path = plain(path);
    let shared = SHARED.contains(&up.as_str()) || SYSTEM.iter().any(|s| up.starts_with(s));
    !shared && path.starts_with(&format!("{up}/"))
}

fn plain(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn folder(p: &Proc) -> Option<String> {
    let path = plain(p.path.as_deref()?);
    path.rsplit_once('/').map(|(dir, _)| dir.to_string()).filter(|d| !d.is_empty())
}

fn program(p: &Proc) -> Group {
    let name = p.name.strip_suffix(".exe").unwrap_or(&p.name).to_string();
    Group { key: p.path.as_deref().map(plain).unwrap_or_else(|| format!("?{name}")), name }
}
