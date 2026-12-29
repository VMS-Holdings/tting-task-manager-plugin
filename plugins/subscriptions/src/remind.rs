//! One notice of the app for the payments that are near. Each payment is told once.
use crate::app::App;
use crate::rpc::Out;
use crate::subs::Sub;
use crate::{day, db};
use chrono::{Duration, NaiveDate};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

const EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Looks now and every hour, however often the app starts the plugin.
pub fn start(app: &Arc<App>) {
    if app.reminding.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        loop {
            match check(&app) {
                Ok(Some((key, vars))) => app.host.notify(key, vars),
                Ok(None) => {}
                Err(e) => eprintln!("notice: {}", e.1),
            }
            thread::sleep(EVERY);
        }
    });
}

/// The notice to show now. What it tells is marked as told.
pub fn check(app: &App) -> Out<Option<(&'static str, Value)>> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let book = app.book(&tx)?;
    let told = db::all(&tx, "SELECT id, reminded_for FROM subs WHERE reminded_for IS NOT NULL", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let near = |x: &Sub| -> Option<NaiveDate> {
        let next = x.next(book.today).filter(|d| *d >= book.today)?;
        let due = !x.sample && x.status != "cancelled" && x.remind > 0 && next - Duration::days(x.remind) <= book.today;
        (due && !told.contains(&(x.id, day::write(next)))).then_some(next)
    };
    let found: Vec<(&Sub, NaiveDate)> = book.in_order().into_iter().filter_map(|x| Some((x, near(x)?))).collect();
    let Some((first, _)) = found.first() else { return Ok(None) };
    for (x, next) in &found {
        tx.execute("UPDATE subs SET reminded_for = ?2 WHERE id = ?1", (x.id, day::write(*next)))?;
    }
    let others = found.len() - 1;
    let sum = found.iter().map(|(x, _)| book.pay(x)).sum::<Option<f64>>();
    let paid = found.iter().filter(|(x, _)| x.autorenew).count();
    let key = match (paid, others, sum) {
        (0, 0, _) => "notice.end_one",
        (0, _, _) => "notice.end_many",
        (n, _, _) if n < found.len() => "notice.both",
        (_, 0, Some(_)) => "notice.pay_one",
        (_, _, Some(_)) => "notice.pay_many",
        (_, 0, None) => "notice.pay_one_plain",
        _ => "notice.pay_many_plain",
    };
    let mut vars = json!({ "name": first.name, "n": others });
    if let Some(sum) = sum.filter(|_| ["notice.pay_one", "notice.pay_many"].contains(&key)) {
        vars["amount"] = json!(book.money.show(crate::cycle::round(sum)));
    }
    tx.commit()?;
    Ok(Some((key, vars)))
}
