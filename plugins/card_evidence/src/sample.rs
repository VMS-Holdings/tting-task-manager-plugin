//! A made-up month to look around in. Taking it away leaves everything a person added, also what uses a part of it.
use crate::book::{Book, File};
use crate::paint::{INK, LINE, Paper, QUIET};
use crate::undo::Keep;
use crate::{dates, edit, files, money, pictures, purposes, requests};
use plugin_kit::db::{all, bump, count, one};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env};

/// Which card pays: the place of its company among the names, and its number.
const CARDS: [&str; 2] = ["5310-****-****-4417", "9445-****-****-2083"];

struct Use {
    shop: usize,
    ago: i64,
    time: &'static str,
    /// In won.
    amount: i64,
    card: usize,
    purpose: &'static str,
    /// Projects and their part of the amount.
    projects: &'static [(usize, i64)],
    user: Option<usize>,
    note: Option<usize>,
    receipt: Option<&'static str>,
}

const NONE: Use = Use {
    shop: 0,
    ago: 0,
    time: "",
    amount: 0,
    card: 0,
    purpose: "",
    projects: &[],
    user: None,
    note: None,
    receipt: None,
};
const USES: [Use; 16] = [
    Use {
        shop: 0,
        ago: 14,
        time: "15:44",
        amount: 45_000,
        card: 1,
        purpose: "seed.office",
        projects: &[(0, 45_000)],
        user: Some(2),
        note: Some(0),
        receipt: Some("a"),
    },
    Use {
        shop: 1,
        ago: 5,
        time: "12:33",
        amount: 120_000,
        card: 1,
        purpose: "seed.meeting",
        projects: &[(1, 60_000), (2, 40_000)],
        user: Some(0),
        note: Some(1),
        receipt: Some("b"),
    },
    Use {
        shop: 2,
        ago: 4,
        time: "11:26",
        amount: 264_000,
        card: 1,
        purpose: "seed.print",
        projects: &[(0, 264_000)],
        user: Some(1),
        note: Some(2),
        receipt: None,
    },
    Use {
        shop: 3,
        ago: 3,
        time: "14:05",
        amount: 18_400,
        purpose: "seed.snack",
        projects: &[(1, 18_400)],
        user: Some(0),
        note: Some(3),
        receipt: Some("c"),
        ..NONE
    },
    Use {
        shop: 3,
        ago: 3,
        time: "14:17",
        amount: 18_400,
        purpose: "seed.snack",
        projects: &[(1, 18_400)],
        user: Some(0),
        note: Some(3),
        receipt: Some("d"),
        ..NONE
    },
    Use {
        shop: 4,
        ago: 17,
        time: "10:31",
        amount: 63_500,
        card: 1,
        purpose: "seed.snack",
        projects: &[(0, 63_500)],
        user: Some(2),
        note: Some(4),
        receipt: Some("e"),
    },
    Use {
        shop: 4,
        ago: 11,
        time: "10:02",
        amount: 63_500,
        card: 1,
        purpose: "seed.snack",
        projects: &[(0, 63_500)],
        user: Some(2),
        note: Some(4),
        receipt: Some("e"),
    },
    Use {
        shop: 5,
        ago: 1,
        time: "08:40",
        amount: 88_000,
        ..NONE
    },
    Use {
        shop: 6,
        ago: 2,
        time: "21:12",
        amount: 154_000,
        ..NONE
    },
    Use {
        shop: 7,
        ago: 8,
        time: "09:51",
        amount: 9_000,
        card: 1,
        purpose: "seed.office",
        projects: &[(2, 9_000)],
        user: Some(1),
        note: Some(5),
        receipt: None,
    },
    Use {
        shop: 8,
        ago: 9,
        time: "16:20",
        amount: -30_000,
        ..NONE
    },
    Use {
        shop: 9,
        ago: 18,
        time: "13:08",
        amount: 72_600,
        purpose: "seed.office",
        projects: &[(2, 72_600)],
        user: Some(1),
        note: Some(6),
        receipt: Some("f"),
        ..NONE
    },
    Use {
        shop: 10,
        ago: 12,
        time: "09:39",
        amount: 41_900,
        ..NONE
    },
    Use {
        shop: 10,
        ago: 12,
        time: "09:40",
        amount: -41_900,
        ..NONE
    },
    Use {
        shop: 11,
        ago: 13,
        time: "18:20",
        amount: 37_200,
        ..NONE
    },
    Use {
        shop: 1,
        ago: 5,
        time: "12:41",
        amount: -20_000,
        card: 1,
        ..NONE
    },
];
const SPLIT: usize = 1;
const RENTED: usize = 7;
const ASKED: usize = 9;
const SETTLED: usize = 11;
const PAID: usize = 12;
const BACK: usize = 13;
const OWN: usize = 14;
const REFUND: usize = 15;

struct Words {
    env: Env,
    currency: String,
}

impl Words {
    fn list(&self, key: &str) -> Vec<String> {
        self.env
            .texts
            .t(&self.env.lang, key, &[])
            .split('|')
            .map(|t| t.trim().to_string())
            .collect()
    }

    fn one(&self, key: &str, n: usize) -> String {
        self.list(key).get(n).cloned().unwrap_or_default()
    }

    /// 45,000 won stand for 45.00 or 4,500 of another currency: all of them end in two zeros.
    fn amount(&self, won: i64) -> i64 {
        if self.currency == "KRW" {
            won
        } else {
            won / 10
        }
    }
}

struct Proof {
    shop: String,
    day: String,
    time: String,
    amount: i64,
    approval: String,
    picture: Vec<u8>,
}

fn approval(n: usize) -> String {
    format!("304188{:02}", n + 1)
}

fn day(ago: i64) -> String {
    dates::iso(dates::plus(dates::today(), -ago))
}

/// Lines in place of words. Their lengths come from the words: two slips that look the same would count as one receipt.
fn blank_slip(title: &str, rows: &[(String, String)]) -> Out<Vec<u8>> {
    let mut blank = image::RgbImage::from_pixel(300, 400, image::Rgb([255, 255, 255]));
    let words =
        std::iter::once(title.to_string()).chain(rows.iter().map(|(l, v)| format!("{l}{v}")));
    for (y, said) in (40..360).step_by(40).zip(words) {
        let long = said
            .bytes()
            .zip(1..)
            .map(|(b, n)| u32::from(b) * n)
            .sum::<u32>()
            % 160;
        (30..110 + long).for_each(|x| blank.put_pixel(x, y, image::Rgb([200, 200, 200])));
    }
    let mut out = std::io::Cursor::new(vec![]);
    blank
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|_| user("error.failed"))?;
    Ok(out.into_inner())
}

/// A slip of paper as shops give it. Without a font for its letters it is only its lines.
fn slip(
    w: &Words,
    title: &str,
    rows: &[(String, String)],
    sum: Option<(String, String)>,
) -> Out<Vec<u8>> {
    let failed = || user("error.failed");
    let Some(mut p) = Paper::new(&w.env.lang, 300.0, 400.0) else {
        return blank_slip(title, rows);
    };
    let mut y = 34.0;
    for line in p.wrap(title, 19.0, true, 248.0) {
        p.text(
            (300.0 - p.wide(&line, 19.0, true)) / 2.0,
            y,
            &line,
            19.0,
            true,
            INK,
        );
        y += 27.0;
    }
    y += 12.0;
    p.fill(26.0, y, 248.0, 0.8, LINE);
    y += 14.0;
    for (label, v) in rows {
        p.text(26.0, y, label, 11.0, false, QUIET);
        p.text_right(274.0, y, v, 11.0, false, INK);
        y += 23.0;
    }
    if let Some((label, v)) = sum {
        p.fill(26.0, y + 2.0, 248.0, 0.8, LINE);
        p.text(26.0, y + 16.0, &label, 15.0, true, INK);
        p.text_right(274.0, y + 16.0, &v, 15.0, true, INK);
    }
    if p.lacks_letters() {
        return blank_slip(title, rows);
    }
    pictures::png(p.print(title, &w.env.lang).ok_or_else(failed)?).ok_or_else(failed)
}

fn receipt(w: &Words, n: usize) -> Out<Proof> {
    let u = &USES[n];
    let t = |key: &str| w.env.texts.t(&w.env.lang, key, &[]);
    let (shop, day, amount) = (
        w.one("sampledata.shops", u.shop),
        day(u.ago),
        w.amount(u.amount),
    );
    let said = money::show(amount, &w.currency, &w.env.lang);
    // The slip of the rented car has no approval number, so that it is only a near match.
    let approval = if n == RENTED {
        String::new()
    } else {
        approval(n)
    };
    let mut rows = vec![
        (t("field.day"), day.clone()),
        (t("field.time"), u.time.to_string()),
    ];
    if !approval.is_empty() {
        rows.push((t("field.approval"), approval.clone()));
    }
    let item = u
        .note
        .map(|n| w.one("sampledata.notes", n))
        .unwrap_or_default();
    rows.push((format!("{} 1", t("sampledata.item")), said.clone()));
    if item.chars().count() <= 24 && !item.is_empty() {
        rows.push((item, String::new()));
    }
    let picture = slip(w, &shop, &rows, Some((t("sampledata.total"), said)))?;
    Ok(Proof {
        shop,
        day,
        time: u.time.to_string(),
        amount,
        approval,
        picture,
    })
}

fn is_there(c: &Connection) -> Out<bool> {
    Ok(count(
        c,
        "SELECT (SELECT count(*) FROM cards WHERE sample = 1) + (SELECT count(*) FROM files WHERE sample = 1) + (SELECT count(*) FROM projects WHERE sample = 1)",
        [],
    )? > 0)
}

pub fn load(app: &App) -> Rpc {
    if is_there(&app.db()?)? {
        return Ok(json!({ "added": false }));
    }
    let env = app.env();
    let currency = env.texts.t(&env.lang, "sampledata.currency", &[]);
    let w = Words { env, currency };
    // Drawing takes a moment, so it is done before the storage is held.
    let mut slips: Vec<(&str, Proof)> = vec![];
    for (n, u) in USES.iter().enumerate() {
        if let Some(key) = u.receipt.filter(|k| slips.iter().all(|(s, _)| s != k)) {
            slips.push((key, receipt(&w, n)?));
        }
    }
    let rented = receipt(&w, RENTED)?;
    let paper = slip(
        &w,
        &w.one("sampledata.approval_doc", 0),
        &[
            (day(USES[SPLIT].ago + 2), String::new()),
            (w.one("sampledata.notes", 1), String::new()),
            (
                w.one("sampledata.users", 0),
                money::show(w.amount(120_000), &w.currency, &w.env.lang),
            ),
        ],
        None,
    )?;
    app.write(|c| {
        if is_there(c)? {
            Ok(json!({ "added": false }))
        } else {
            put(c, &w, &slips, &rented, &paper)
        }
    })
}

fn put_project(c: &Connection, n: usize, name: &str) -> Out<i64> {
    if let Some(id) = one(c, "SELECT id FROM projects WHERE name = ?1", [name], |r| {
        r.get(0)
    })? {
        return Ok(id);
    }
    edit::insert(
        c,
        "projects",
        &map(
            json!({ "name": name, "number": format!("P-{:02}", n + 1), "color": n, "sample": true }),
        ),
    )
}

fn map(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn put(c: &Connection, w: &Words, slips: &[(&str, Proof)], rented: &Proof, paper: &[u8]) -> Rpc {
    let (names, users, issuers, shops, notes) = (
        w.list("sampledata.projects"),
        w.list("sampledata.users"),
        w.list("sampledata.issuers"),
        w.list("sampledata.shops"),
        w.list("sampledata.notes"),
    );
    let at = |list: &[String], n: usize| list.get(n).cloned().unwrap_or_default();
    let mut projects = vec![];
    for (n, name) in names.iter().enumerate() {
        projects.push(put_project(c, n, name)?);
    }
    let file = |kind: &str, p: &Proof| -> Out<i64> {
        let id = files::store(
            c,
            &w.env,
            &format!("{}_{}.png", p.shop, p.day),
            &p.picture,
            kind,
        )?;
        edit::update(
            c,
            "files",
            id,
            &map(
                json!({ "sample": true, "day": p.day, "time": p.time, "shop": p.shop, "amount": p.amount, "currency": w.currency, "approval": p.approval, "reading": "read" }),
            ),
        )?;
        Ok(id)
    };
    let mut proofs = vec![];
    for (key, p) in slips {
        proofs.push((*key, file("receipt", p)?));
    }
    file("receipt", rented)?;
    let link = |file: i64, card: i64, pos: i64| {
        c.execute(
            "INSERT INTO links (file, card, pos) VALUES (?1, ?2, ?3)",
            [file, card, pos],
        )
    };
    let mut keep = Keep::default();
    let mut ids = vec![];
    for (n, u) in USES.iter().enumerate() {
        let amount = w.amount(u.amount);
        let vat = (n != REFUND).then_some(amount / 11);
        let place = match n {
            PAID | BACK => "canceled",
            OWN => "own",
            _ => "list",
        };
        let id = edit::put(
            c,
            &mut map(
                json!({ "sample": true, "batch": "sample", "day": day(u.ago), "time": u.time, "shop": at(&shops, u.shop), "issuer": at(&issuers, u.card), "number": CARDS[u.card], "approval": approval(n), "amount": amount, "currency": w.currency,
                "vat": vat, "status": if amount < 0 { "canceled" } else { "approved" }, "place": place }),
            ),
        )?;
        ids.push(id);
        if let Some((_, proof)) = u.receipt.and_then(|k| proofs.iter().find(|p| p.0 == k)) {
            link(*proof, id, 1)?;
        }
        if u.projects.is_empty() {
            continue;
        }
        c.execute("DELETE FROM splits WHERE card = ?1", [id])?;
        let purpose = purposes::seeded(c, &w.env, u.purpose)?;
        for (pos, (project, part)) in u.projects.iter().enumerate() {
            let line = json!({ "card": id, "pos": pos, "purpose": purpose, "project": projects.get(*project), "user": u.user.map(|n| at(&users, n)), "posted": day(u.ago), "note": u.note.map(|n| at(&notes, n)), "amount": w.amount(*part), "state": if n == SETTLED { "settled" } else { "open" } });
            edit::insert(c, "splits", &map(line))?;
        }
        edit::recount(c, &mut keep, id)?;
    }
    for (refund, of) in [(BACK, PAID), (REFUND, SPLIT)] {
        c.execute(
            "UPDATE cards SET original = ?2 WHERE id = ?1",
            [ids[refund], ids[of]],
        )?;
        edit::recount(c, &mut keep, ids[of])?;
    }
    let doc = files::store(
        c,
        &w.env,
        &format!("{}.png", w.one("sampledata.approval_doc", 0)),
        paper,
        "approval",
    )?;
    edit::update(
        c,
        "files",
        doc,
        &map(
            json!({ "sample": true, "doc_number": "A-017", "doc_state": "done", "day": day(USES[SPLIT].ago + 2), "amount": null, "reading": "read" }),
        ),
    )?;
    link(doc, ids[SPLIT], 2)?;
    let (who, due) = (at(&users, 1), day(-3));
    let book = Book::read(c)?;
    let text = book
        .card(ids[ASKED])
        .map(|card| requests::plain(&w.env, &[card], &who, &due, ""))
        .unwrap_or_default();
    requests::add(
        c,
        &json!({ "cards": [ids[ASKED]], "who": who, "due": due, "text": text }),
    )?;
    bump(c)?;
    Ok(json!({ "added": true }))
}

pub fn clear(c: &Connection, env: &Env) -> Rpc {
    let ids = all(c, "SELECT id FROM cards WHERE sample = 1", [], |r| {
        r.get::<_, i64>(0)
    })?;
    let book = Book::read(c)?;
    let is_own = |id: &&i64| !ids.contains(id);
    for card in ids.iter().filter_map(|id| book.card(*id)) {
        c.execute("DELETE FROM cards WHERE id = ?1", [card.id])?;
        for own in card.original.iter().chain(&card.refunds).filter(is_own) {
            edit::touch(c, &mut Keep::default(), "cards", *own)?;
            edit::recount(c, &mut Keep::default(), *own)?;
            c.execute(
                "UPDATE cards SET place = 'list' WHERE id = ?1 AND place = 'canceled'",
                [own],
            )?;
        }
    }
    let gone: Vec<&File> = book
        .files
        .values()
        .filter(|f| f.sample && f.cards.iter().all(|id| ids.contains(id)))
        .collect();
    for f in gone {
        files::erase(c, env, f)?;
    }
    for (table, column) in [("projects", "project"), ("purposes", "purpose")] {
        c.execute(&format!("DELETE FROM {table} WHERE sample = 1 AND id NOT IN (SELECT {column} FROM splits WHERE {column} IS NOT NULL)"), [])?;
    }
    // What is left of it belongs to something a person added.
    for table in ["projects", "purposes", "files", "requests"] {
        c.execute(
            &format!("UPDATE {table} SET sample = 0, rev = rev + 1 WHERE sample = 1"),
            [],
        )?;
    }
    bump(c)?;
    Ok(json!({ "n": ids.len() }))
}
