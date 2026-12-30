//! One notice a day: how much is late and how much is coming up.
use crate::app::App;
use crate::db::{put_setting, setting};
use crate::rpc::Rpc;
use serde_json::json;

pub fn check(app: &App) -> Rpc {
    let b = app.book()?;
    let count = |state: &str| b.jobs.iter().filter(|j| j.state == state).count();
    let (overdue, soon) = (count("overdue"), count("soon"));
    let mut sent = false;
    let at = chrono::NaiveTime::parse_from_str(&b.settings.notify_at, "%H:%M").unwrap_or_default();
    if b.settings.notify && app.time() >= at && overdue + soon > 0 {
        let mut c = app.db()?;
        let tx = c.transaction()?;
        let today = b.today.to_string();
        // Days compare as text. A clock set back finds a later day here and stays quiet.
        sent = setting(&tx, "noticed")?.as_str().is_none_or(|last| last < today.as_str());
        if sent {
            put_setting(&tx, "noticed", &json!(today))?;
        }
        tx.commit()?;
    }
    if sent {
        app.host.notify("notice.today", json!({ "overdue": overdue, "soon": soon }));
    }
    Ok(json!({ "sent": sent, "overdue": overdue, "soon": soon }))
}
