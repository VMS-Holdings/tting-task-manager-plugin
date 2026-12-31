//! Made-up decks to look around in, in the language of the screen. The words are in the locale files, how they are laid out is here.
mod drawings;
use crate::cx::Cx;
use crate::drafts::lang_here;
use crate::model::*;
use crate::store::{self, Item, Plan};
use crate::words::{ItemWords, SlideWords};
use crate::{edits, pictures};
use drawings::{CARD, CUP, DESK, DOOR, LIST};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::json;

struct Page {
    layout: &'static str,
    /// Which of the texts it has besides the title: text, points, items, quote, rows, notes.
    has: &'static [&'static str],
    drawing: &'static str,
}

const fn page(layout: &'static str, has: &'static [&'static str], drawing: &'static str) -> Page {
    Page { layout, has, drawing }
}

const CAFE: [Page; 8] = [
    page("cover", &["text"], CUP),
    page("cols3", &["items"], ""),
    page("chart", &["rows", "text"], ""),
    page("text_pic", &["points"], CARD),
    page("timeline", &["items"], ""),
    page("numbers", &["items"], ""),
    page("quote", &["quote"], ""),
    page("pic_text", &["points"], LIST),
];
const FIRST_WEEK: [Page; 6] = [
    page("cover", &["text", "notes"], DESK),
    page("timeline", &["items", "notes"], ""),
    page("icons", &["items", "notes"], ""),
    page("table", &["rows", "notes"], ""),
    page("boxes", &["items", "notes"], ""),
    page("text_pic", &["points", "notes"], DOOR),
];
const FIRST_WEEK_ICONS: [&str; 4] = ["phone", "shield", "book", "people"];
const DRAFT_ITEMS: usize = 5;

/// A text with lines and ` | ` between the parts of each.
fn cells(text: &str) -> Vec<Vec<String>> {
    text.lines().map(|l| l.split('|').map(|c| c.trim().to_string()).collect()).collect()
}

fn slide(cx: &Cx, c: &Connection, at: &str, p: &Page) -> Out<Slide> {
    let t = |key: &str| if p.has.contains(&key) { cx.t(&format!("{at}.{key}"), &[]) } else { String::new() };
    let title = cx.t(&format!("{at}.title"), &[]);
    let items = cells(&t("items"));
    let quote = cells(&t("quote")).into_iter().next().unwrap_or_default();
    let part = |r: &[String], n: usize| r.get(n).cloned().unwrap_or_default();
    let words = SlideWords {
        layout: p.layout.into(),
        title: title.clone(),
        text: t("text"),
        points: t("points").lines().map(String::from).collect(),
        items: items.iter().enumerate().map(|(n, r)| ItemWords { title: part(r, 0), text: part(r, 1), value: part(r, 2), icon: if p.layout == "icons" { FIRST_WEEK_ICONS[n % 4].into() } else { String::new() } }).collect(),
        quote: part(&quote, 0),
        by: part(&quote, 1),
        chart: if p.layout == "chart" { "column".into() } else { String::new() },
        rows: cells(&t("rows")),
        notes: t("notes"),
        picture: String::new(),
    };
    let mut s = words.slide(&cx.env.lang);
    // In the chart the words are a remark under it.
    if p.layout == "chart" {
        s.blocks.reverse();
        if let Some(Kind::Text { kind, .. }) = s.blocks.last_mut().map(|b| &mut b.kind) {
            *kind = "small".into();
        }
    }
    if p.layout == "quote" {
        s.ground.color = "3".into();
    }
    if !p.drawing.is_empty() {
        let pic = pictures::add_drawing(c, p.drawing, &title, true)?;
        let at = if p.layout == "pic_text" { "left" } else { "right" };
        s.accent = Accent { at: at.into(), pic: Pic { pic, fit: "contain".into(), alt: title, ..Pic::default() } };
    }
    Ok(s)
}

fn deck(cx: &Cx, c: &Connection, name: &str, pages: &[Page], theme: &str, header: Header, starred: bool) -> Out<()> {
    let slides = pages.iter().enumerate().map(|(n, p)| slide(cx, c, &format!("sample.{name}.{}", n + 1), p)).collect::<Out<Vec<Slide>>>()?;
    let look = Look { theme: theme.into(), lang: lang_here(&cx.env.lang), header, ..Look::default() };
    let title = cx.t(&format!("sample.{name}.name"), &[]);
    store::add_deck(c, &Deck { title, look, starred, sample: true, slides, ..Deck::default() }).map(|_| ())
}

/// False when it is there already.
pub fn load(cx: &Cx, c: &Connection) -> Out<bool> {
    if db::count(c, "SELECT count(*) FROM decks WHERE sample = 1 AND trashed IS NULL", [])? > 0 {
        return Ok(false);
    }
    clear(c)?;
    let line = |key: &str| Corner { kind: "text".into(), text: cx.t(key, &[]), ..Corner::default() };
    let number = Corner { kind: "number".into(), ..Corner::default() };
    deck(cx, c, "week", &FIRST_WEEK, "forest", Header { bl: line("sample.week.footer"), br: number, skip_first: true, ..Header::default() }, false)?;
    deck(cx, c, "cafe", &CAFE, "harbor", Header::default(), true)?;
    let draft = Draft { input: cx.t("sample.draft.topic", &[]), count: DRAFT_ITEMS as u16, lang: lang_here(&cx.env.lang), theme: "peach".into(), ..Draft::default() };
    let items = (1..=DRAFT_ITEMS).map(|n| Item { text: cx.t(&format!("sample.draft.{n}"), &[]), ..Item::default() }).collect();
    store::add_draft(c, &Plan { draft, step: "outline".into(), sample: true, items, ..Plan::default() })?;
    Ok(true)
}

/// What the person has made their own stays, without the mark. `kept` says how many.
pub fn clear(c: &Connection) -> Rpc {
    let (mut removed, mut kept) = (0, 0);
    for id in db::all(c, "SELECT id FROM decks WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        if edits::touched(c, &format!("deck:{id}"))? {
            c.execute("UPDATE decks SET sample = 0 WHERE id = ?1", [id])?;
            kept += 1;
        } else {
            store::purge(c, &[id])?;
            removed += 1;
        }
    }
    for id in db::all(c, "SELECT id FROM drafts WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        let made = db::count(c, "SELECT count(*) FROM drafts WHERE id = ?1 AND deck_id IS NOT NULL", [id])? > 0;
        if made || edits::touched(c, &format!("draft:{id}"))? {
            c.execute("UPDATE drafts SET sample = 0 WHERE id = ?1", [id])?;
            continue;
        }
        c.execute("DELETE FROM outline_items WHERE draft_id = ?1", [id])?;
        c.execute("DELETE FROM changes WHERE owner = ?1", [format!("draft:{id}")])?;
        c.execute("DELETE FROM drafts WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(json!({ "removed": removed, "kept": kept }))
}
