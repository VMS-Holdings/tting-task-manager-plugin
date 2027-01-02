//! Tells the person when a post is due. The app calls this every minute.
use crate::app::App;
use crate::rpc::Out;
use crate::when::MINUTE;
use crate::{db, files, model};
use serde_json::json;

/// Longer than the pause between two looks: what is older passed while the app was closed.
const FRESH: i64 = 5 * MINUTE;

pub fn tick(app: &App) -> Out<()> {
    let due = app.quiet(|cx| {
        let sql = "SELECT p.id FROM posts p JOIN variants v ON v.post_id = p.id JOIN channels c ON c.id = v.channel_id
            WHERE p.status = 'scheduled' AND p.at <= ?1 AND p.told_at IS NOT p.at AND NOT p.sample AND NOT c.paused ORDER BY p.at, p.id";
        let ids: Vec<i64> = db::all(cx, sql, [cx.now], |r| r.get(0))?;
        let mut due = vec![];
        for id in ids {
            cx.execute("UPDATE posts SET told_at = at WHERE id = ?1", [id])?;
            let p = model::post(cx, id)?;
            let text = model::short(&p.variants[0].text(), 40);
            let text = if text.is_empty() { cx.t("post.empty_text") } else { text };
            due.push((model::channel(cx, p.channels()[0])?.name, text, cx.now - p.at.unwrap_or(0) < FRESH));
        }
        Ok(due)
    })?;
    // Switched off, they still count as told, so switching on does not bring up old ones.
    if app.env().config["remind"] != false {
        match &due[..] {
            [] => {}
            [(channel, text, true)] => app.host.notify("notice.due", json!({ "channel": channel, "text": text })),
            many => app.host.notify("notice.due_many", json!({ "n": many.len() })),
        }
    }
    files::sweep_hourly(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::lock;
    use crate::tests::{call, channel, clock, draft, seoul};
    use crate::when;
    use serde_json::Value;

    #[test]
    fn tells_each_post_once() {
        let app = seoul();
        let (ch, quiet) = (channel(&app, "x", "이웃", json!([])), channel(&app, "x", "쉼", json!([])));
        let at = |ch: i64, text: &str, time: &str| {
            let id = draft(&app, &[ch], text);
            call(&app, "post.schedule", json!({ "id": id, "how": "at", "date": "2026-12-30", "time": time }));
            id
        };
        let heard = || {
            tick(&app).unwrap();
            std::mem::take(&mut *lock(&app.host.said))
        };
        let a = at(ch, &"가".repeat(50), "11:00");
        at(quiet, "b", "11:00");
        call(&app, "channel.pause", json!({ "id": quiet, "on": true }));
        assert!(heard().is_empty());
        clock("2026-12-30 11:00");
        assert_eq!(heard(), [("notice.due".to_string(), json!({ "channel": "이웃", "text": format!("{}…", "가".repeat(39)) }))]);
        assert!(heard().is_empty());
        call(&app, "post.move", json!({ "id": a, "date": "2026-12-30", "time": "12:00" }));
        at(ch, "c", "12:30");
        clock("2026-12-30 13:00");
        assert_eq!(heard(), [("notice.due_many".to_string(), json!({ "n": 2 }))]);
        at(ch, "late", "13:30");
        clock("2026-12-30 18:00");
        assert_eq!(heard()[0].1, json!({ "n": 1 }), "it passed while the app was closed");
        app.handle("config_changed", &json!({ "config": { "remind": false } })).unwrap();
        at(ch, "off", "18:30");
        clock("2026-12-30 18:30");
        assert!(heard().is_empty());
        call(&app, "sample.load", json!({}));
        app.handle("config_changed", &json!({ "config": { "remind": true } })).unwrap();
        assert!(heard().is_empty(), "the sample is never told");
    }

    #[test]
    fn clears_files_that_nothing_uses() {
        use base64::Engine;
        let app = seoul();
        let bytes = b"\x89PNG\r\n\x1a\n0123456789";
        let up = |name: &str| {
            let id = call(&app, "file.begin", json!({ "name": name, "mime": "", "size": bytes.len() }))["upload"].clone();
            for part in [&bytes[..9], &bytes[9..]] {
                call(&app, "file.piece", json!({ "upload": id, "data": base64::engine::general_purpose::STANDARD.encode(part) }));
            }
            call(&app, "file.end", json!({ "upload": id, "thumb": "data:image/jpeg;base64,AA==", "w": 3, "h": 2 }))["file"].clone()
        };
        let (a, b) = (up("../../빵.png"), up("b.png"));
        assert_eq!((&a["name"], &a["kind"], &a["w"], &a["missing"]), (&json!("빵.png"), &json!("image"), &json!(3), &json!(false)));
        assert_eq!(call(&app, "file.read", json!({ "id": a["id"], "at": 8, "size": 4 })), json!({ "data": "MDEyMw==", "next": 12, "done": false }));
        let post = call(&app, "post.save", json!({ "variants": [{ "channel": null, "parts": [""], "files": [a["id"]] }], "tags": [] }))["id"].clone();
        let data = app.env().data;
        let c = app.db().unwrap();
        assert_eq!(files::sweep(&c, &data, when::now() - when::DAY).unwrap(), 0, "a day has not passed");
        assert_eq!(files::sweep(&c, &data, when::now() + when::DAY).unwrap(), 1);
        let look = call(&app, "file.thumbs", json!({ "ids": [a["id"], b["id"]] }))["thumbs"].clone();
        assert_eq!((&look[a["id"].to_string()]["data"], &look[b["id"].to_string()]), (&json!("data:image/jpeg;base64,AA=="), &json!({ "missing": true })));
        let place = call(&app, "file.save", json!({ "id": a["id"] }))["file"].as_str().unwrap().to_string();
        std::fs::remove_file(data.join(place)).unwrap();
        assert_eq!(call(&app, "post.get", json!({ "id": post }))["files"][a["id"].to_string()]["missing"], true);
        assert_eq!(crate::tests::fails(&app, "file.save", json!({ "id": a["id"] })), "error.file_missing");
        let new = up("new.png");
        call(&app, "file.replace", json!({ "id": a["id"], "with": new["id"] }));
        assert_eq!(call(&app, "post.get", json!({ "id": post }))["files"][a["id"].to_string()]["name"], "new.png");
    }

    #[test]
    fn takes_only_pictures_and_videos_from_its_own_folder() {
        use crate::tests::fails;
        let app = seoul();
        for (name, size, why) in [("a.svg", 10, "error.file_type"), ("a.exe", 10, "error.file_type"), ("a.png", 10 * 1024 * 1024 + 1, "error.file_image_big"), ("a.mp4", 500 * 1024 * 1024 + 1, "error.file_video_big")] {
            assert_eq!(fails(&app, "file.begin", json!({ "name": name, "size": size })), why);
        }
        let up = |size: usize, data: &str| {
            let id = call(&app, "file.begin", json!({ "name": "a.png", "size": size }))["upload"].clone();
            app.call("file.piece", &json!({ "upload": id, "data": data })).and_then(|_| app.call("file.end", &json!({ "upload": id }))).unwrap_err().1
        };
        assert_eq!(up(3, "MDEyMw=="), "error.failed", "more than was said");
        assert_eq!(up(9, "MDEyMw=="), "error.failed", "less than was said");
        assert_eq!(up(4, "PHN2"), "error.failed");
        assert_eq!(up(4, "PHN2Zw=="), "error.file_type", "not a picture inside");
        assert_eq!(fails(&app, "file.piece", json!({ "upload": "../../x", "data": "" })), "error.failed");
        let data = app.env().data;
        std::fs::create_dir_all(data.join("drops/1")).unwrap();
        std::fs::write(data.join("drops/1/a.gif"), "GIF89a").unwrap();
        std::fs::write(data.join("secret.gif"), "GIF89a").unwrap();
        std::fs::write(std::env::temp_dir().join("content_calendar_outside.gif"), "GIF89a").unwrap();
        for path in ["secret.gif", "drops/../secret.gif", "drops/../../x", "/etc/passwd", "drops/1", "drops/none.gif"] {
            assert!(app.call("file.take", &json!({ "path": path, "name": "a.gif" })).is_err(), "{path}");
        }
        assert!(app.call("file.take", &json!({ "path": std::env::temp_dir().join("content_calendar_outside.gif"), "name": "a.gif" })).is_err());
        let taken = call(&app, "file.take", json!({ "path": data.join("drops/1/a.gif"), "name": "눈.gif" }))["file"].clone();
        assert_eq!((&taken["name"], &taken["size"], data.join("drops/1").exists(), data.join("secret.gif").exists()), (&json!("눈.gif"), &json!(6), false, true));
        assert_ne!(taken["id"], Value::Null);
    }
}
