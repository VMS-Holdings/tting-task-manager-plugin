//! What other plugins can ask for: when posts are to go up, and no more of a post than it takes to recognize it.
use crate::model::{self, Channel, Cx, Post, Variant, short};
use crate::rpc::{Fault, Out, Rpc};
use crate::rules;
use chrono::{DateTime, SecondsFormat};
use serde_json::{Value, json};
use std::collections::HashMap;

const MOST: usize = 500;
const TITLE: usize = 60;

struct Row {
    id: i64,
    at: i64,
    draft: bool,
    title: Option<String>,
    channels: Vec<String>,
}

fn moment(args: &Value, key: &str) -> Out<i64> {
    let read = args[key].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok());
    read.map(|t| t.timestamp_millis()).ok_or_else(|| Fault(-32602, format!("`{key}` must be a moment such as 2027-01-01T00:00:00Z")))
}

/// The title box when the service shows one, else the beginning of the text.
fn title(v: &Variant, on: Option<&Channel>) -> Option<String> {
    let boxed = on.filter(|ch| rules::has_field(ch.rules(), &v.kind, "title")).and_then(|_| v.extra.get("title")?.as_str());
    [boxed.unwrap_or_default(), &v.text()].into_iter().map(|t| short(t, TITLE)).find(|t| !t.is_empty())
}

/// Posts still to go up from one moment until another. The same post for several channels at one time is one row.
pub fn dates(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = (moment(args, "from")?, moment(args, "to")?);
    let channels: HashMap<i64, Channel> = model::channels(cx)?.into_iter().map(|c| (c.id, c)).collect();
    let cond = "status IN ('draft', 'scheduled') AND NOT sample AND at >= ?1 AND at < ?2 ORDER BY at, id LIMIT ?3";
    let mut posts = model::posts(cx, cond, (from, to, MOST as i64 + 1))?;
    posts.sort_by_key(|p| (p.at, p.id));
    let more = posts.len() > MOST;
    posts.truncate(MOST);
    let mut rows: Vec<Row> = vec![];
    let mut seen: HashMap<(String, Option<i64>, bool), usize> = HashMap::new();
    for Post { id, at, grp, status, variants, .. } in posts {
        let draft = status == "draft";
        let n = *seen.entry((grp, at, draft)).or_insert_with(|| {
            rows.push(Row { id, at: at.unwrap_or_default(), draft, title: None, channels: vec![] });
            rows.len() - 1
        });
        let row = &mut rows[n];
        for v in &variants {
            let on = v.channel.and_then(|id| channels.get(&id));
            row.title = row.title.take().or_else(|| title(v, on));
            let name = on.map(|ch| cx.t(&format!("service.{}", ch.service)));
            if let Some(name) = name.filter(|name| !row.channels.contains(name)) {
                row.channels.push(name);
            }
        }
    }
    let written = |at: i64| DateTime::from_timestamp_millis(at).map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true));
    let row = |r: &Row| json!({ "id": r.id.to_string(), "at": written(r.at), "draft": r.draft, "title": r.title, "channels": r.channels });
    Ok(json!({ "dates": rows.iter().map(row).collect::<Vec<_>>(), "more": more }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::db;
    use crate::tests::{call, channel, clock, draft, fails, said, seoul};
    use crate::tools::PLANNED;

    fn year(app: &App) -> Value {
        call(app, PLANNED, json!({ "from": "2026-12-01T00:00:00Z", "to": "2027-12-01T00:00:00Z" }))["result"].clone()
    }

    fn plan(app: &App, channels: &[i64], text: &str, date: &str, time: &str) -> i64 {
        let id = draft(app, channels, text);
        call(app, "post.schedule", json!({ "id": id, "how": "at", "date": date, "time": time }));
        id
    }

    #[test]
    fn gives_only_what_is_still_to_go_up() {
        let app = seoul();
        call(&app, "sample.load", json!({}));
        assert_eq!(year(&app), json!({ "dates": [], "more": false }), "the sample stays here");
        let x = channel(&app, "x", "들꽃상점", json!([]));
        let late = plan(&app, &[x], "지난 글", "2026-12-30", "11:00");
        let up = plan(&app, &[x], "올린 글", "2026-12-30", "11:30");
        draft(&app, &[x], "시각 없는 초안");
        call(&app, "ideas.add", json!({ "items": [{ "title": "소재", "body": "" }] }));
        let timed = call(&app, "post.save", json!({ "variants": [said(None, "")], "tags": [], "kept": true, "date": "2027-01-02" }));
        assert_eq!(timed["id"], Value::Null, "nothing in it");
        let timed = call(&app, "post.save", json!({ "variants": [said(None, "새해 인사\n\n올해도 고마웠어요")], "tags": [], "kept": true, "date": "2027-01-02", "time": "08:00" }))["id"].clone();
        clock("2026-12-30 12:00");
        call(&app, "post.posted", json!({ "id": up }));
        assert_eq!(year(&app), json!({ "more": false, "dates": [
            { "id": late.to_string(), "at": "2026-12-30T02:00:00Z", "draft": false, "title": "지난 글", "channels": ["X"] },
            { "id": timed.to_string(), "at": "2027-01-01T23:00:00Z", "draft": true, "title": "새해 인사 올해도 고마웠어요", "channels": [] },
        ] }));
    }

    #[test]
    fn one_post_for_several_channels_is_one_row_for_each_time() {
        let app = seoul();
        let all = [channel(&app, "x", "가", json!([])), channel(&app, "threads", "나", json!([])), channel(&app, "x", "다", json!([]))];
        plan(&app, &all, "겨울 메뉴", "2027-01-05", "09:00");
        let rows = || year(&app)["dates"].as_array().unwrap().iter().map(|r| (r["at"].clone(), r["channels"].clone())).collect::<Vec<_>>();
        assert_eq!(rows(), [(json!("2027-01-05T00:00:00Z"), json!(["X", "Threads"]))]);
        let second = db::one(&app.db().unwrap(), "SELECT post_id FROM variants WHERE channel_id = ?1", [all[1]], |r| r.get::<_, i64>(0)).unwrap().unwrap();
        call(&app, "post.move", json!({ "id": second, "date": "2027-01-05", "time": "18:00" }));
        assert_eq!(rows(), [(json!("2027-01-05T00:00:00Z"), json!(["X"])), (json!("2027-01-05T09:00:00Z"), json!(["Threads"]))]);
        plan(&app, &all[..1], "겨울 메뉴", "2027-01-05", "18:00");
        assert_eq!(rows().len(), 3, "another post at the same time is its own row");
    }

    #[test]
    fn the_moment_does_not_depend_on_a_zone() {
        let app = seoul();
        let x = call(&app, "channel.save", json!({ "service": "x", "name": "뉴욕", "tz": "America/New_York", "schedule": (0..7).map(|_| json!({ "on": true, "times": ["20:00"] })).collect::<Vec<_>>(), "goal": 0 }))["id"].as_i64().unwrap();
        let id = draft(&app, &[x], "뉴욕 저녁");
        call(&app, "post.schedule", json!({ "id": id, "how": "next" }));
        let of = |from: &str, to: &str| call(&app, PLANNED, json!({ "from": from, "to": to }))["result"]["dates"].as_array().unwrap().iter().map(|r| r["at"].clone()).collect::<Vec<_>>();
        assert_eq!(of("2026-12-31T01:00:00Z", "2026-12-31T01:01:00Z"), ["2026-12-31T01:00:00Z"]);
        assert_eq!(of("2026-12-30T20:00:00-05:00", "2026-12-31T00:00:00-05:00").len(), 1);
        assert!(of("2026-12-30T00:00:00Z", "2026-12-31T01:00:00Z").is_empty(), "the end is not counted");
        call(&app, "settings.set", json!({ "tz": "Europe/Paris" }));
        assert_eq!(of("2026-12-31T00:00:00Z", "2027-01-01T00:00:00Z"), ["2026-12-31T01:00:00Z"]);
        for args in [json!({}), json!({ "from": "2026-12-31", "to": "2027-01-01T00:00:00Z" })] {
            assert!(fails(&app, PLANNED, args).contains("`from`"));
        }
    }

    #[test]
    fn a_post_is_named_by_its_title_or_how_it_begins() {
        let app = seoul();
        let (tube, news) = (channel(&app, "youtube", "가", json!([])), channel(&app, "google", "나", json!([])));
        let named = |channel: i64, kind: &str, text: &str| {
            let v = json!({ "channel": channel, "kind": kind, "parts": [text], "extra": { "title": "제목 칸" }, "files": [] });
            call(&app, "post.save", json!({ "variants": [v], "tags": [], "kept": true, "date": "2027-01-02", "time": "08:00" }))["id"].to_string()
        };
        let ids = [named(tube, "", "본문"), named(news, "news", "소식 본문"), named(news, "offer", "할인 본문"), named(tube, "", &"가나다 ".repeat(40))];
        let blank = named(news, "news", "");
        let given = year(&app);
        let title = |id: &String| given["dates"].as_array().unwrap().iter().find(|r| r["id"] == **id).unwrap()["title"].clone();
        assert_eq!(ids.each_ref().map(title), ["제목 칸", "소식 본문", "제목 칸", "제목 칸"], "a hidden title box does not count");
        assert_eq!(title(&blank), Value::Null);
        let long = draft(&app, &[], &"가나다 ".repeat(40));
        call(&app, "post.save", json!({ "id": long, "variants": [said(None, &"가나다 ".repeat(40))], "tags": [], "kept": true, "date": "2027-01-03", "time": "08:00" }));
        let clipped = year(&app)["dates"].as_array().unwrap().last().unwrap()["title"].as_str().unwrap().to_string();
        assert!(clipped.ends_with('…') && clipped.chars().count() <= TITLE, "{clipped}");
    }

    #[test]
    fn gives_the_same_through_the_tool() {
        let app = seoul();
        let x = channel(&app, "x", "가", json!([]));
        plan(&app, &[x], "겨울 메뉴", "2027-01-05", "09:00");
        let host = json!({ "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") });
        let given = app.handle("activate", &json!({ "host": host })).unwrap();
        assert!(given["methods"].as_array().unwrap().contains(&json!(PLANNED)));
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == PLANNED).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        let found = call(&app, PLANNED, json!({ "from": "2026-12-01T00:00:00Z", "to": "2027-12-01T00:00:00Z" }));
        assert_eq!(found["result"], json!({ "more": false, "dates": [{ "id": found["result"]["dates"][0]["id"], "at": "2027-01-05T00:00:00Z", "draft": false, "title": "겨울 메뉴", "channels": ["X"] }] }));
        assert!(app.call("share.dates", &json!({})).is_err_and(|e| e.0 == crate::rpc::NOT_FOUND));
        assert_eq!(found["summary"], "1 posts. Times are in UTC, the screen is in Asia/Seoul.");
        for args in [json!({}), json!({ "from": "2026-12-31", "to": "2027-01-01T00:00:00Z" })] {
            assert!(fails(&app, PLANNED, args).contains("`from"));
        }
    }

    #[test]
    fn says_when_there_are_too_many() {
        let app = seoul();
        app.write(|cx| {
            for n in 0..=MOST as i64 {
                let v = Variant { parts: vec![format!("글 {n}")], ..Variant::default() };
                Post { at: Some(cx.now + n * 60_000), ..Post::draft(cx.now, vec![v]) }.insert(cx)?;
            }
            Ok(())
        })
        .unwrap();
        let given = year(&app);
        assert_eq!((given["dates"].as_array().unwrap().len(), &given["more"]), (MOST, &json!(true)));
        assert_eq!(given["dates"][0]["title"], "글 0");
    }
}
