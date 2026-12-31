use super::{app, call, samples, wrong};
use crate::num;
use crate::pdf::{self, width, wrap};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

/// A round stamp whose outside does not show.
fn stamp(w: u32, h: u32) -> String {
    let dots: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| {
            let (dx, dy) = (f64::from(x) / f64::from(w) * 2.0 - 1.0, f64::from(y) / f64::from(h) * 2.0 - 1.0);
            [20, 70, 150, if dx * dx + dy * dy < 0.9 { 255 } else { 0 }]
        }))
        .collect();
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&dots).unwrap();
    BASE64_STANDARD.encode(out)
}

fn texts(paper: &Value) -> Vec<String> {
    paper["pages"].as_array().unwrap().iter().flat_map(|p| p.as_array().unwrap()).filter(|o| o["t"] == "text").map(|o| o["v"].as_str().unwrap().to_string()).collect()
}

fn saved(app: &App, id: &Value) -> Vec<u8> {
    let r = call(app, "paper.save", json!({ "id": id }));
    std::fs::read(app.env().data.join(r["file"].as_str().unwrap())).unwrap()
}

#[test]
fn the_statement_in_seven_languages() {
    let app = app();
    let [a, _, c] = samples(&app);
    for lang in plugin_kit::LANGS {
        let p = call(&app, "paper.set", json!({ "id": a, "set": { "lang": lang } }));
        let all = texts(&p);
        for part in ["43,050.00", "07:12", "2611"] {
            assert!(all.iter().any(|t| t.contains(part)), "{lang}: {part}");
        }
        assert!(all.iter().all(|t| !t.contains('{') && !t.contains("paper.") && !t.contains("term.")), "{lang}: {all:?}");
        for o in p["pages"].as_array().unwrap().iter().flat_map(|p| p.as_array().unwrap()).filter(|o| o["t"] == "text") {
            let (x, wide) = (o["x"].as_f64().unwrap(), width(o["v"].as_str().unwrap(), o["s"].as_f64().unwrap(), o["b"] == true));
            let left = match o["a"].as_str().unwrap() {
                "r" => x - wide,
                "c" => x - wide / 2.0,
                _ => x,
            };
            assert!(left >= 47.0 && left + wide <= 548.0, "{lang}: {o}");
        }
    }
    call(&app, "paper.set", json!({ "id": c, "set": { "lang": "en" } }));
    assert!(texts(&call(&app, "paper", json!({ "id": c })))[0].contains('('), "a ship still in port has an interim statement");
}

#[test]
fn a_long_timetable_repeats_its_head() {
    let app = app();
    let [_, id, _] = samples(&app);
    let v = call(&app, "open", json!({ "id": id }));
    let from = v["ports"]["p1"]["start"].as_str().and_then(num::at).unwrap();
    let records: Vec<Value> = (0..60).map(|n| json!({ "kind": "stop", "from": num::at_text(from + n * 60), "to": num::at_text(from + n * 60 + 20), "why": "Rain" })).collect();
    call(&app, "import.apply", json!({ "id": id, "v": v["calc"]["v"], "mode": "replace", "parts": [{ "port": "p1", "times": [], "records": records }] }));
    let p = call(&app, "paper", json!({ "id": id }));
    let pages = p["pages"].as_array().unwrap();
    assert!(pages.len() > 2);
    for (n, page) in pages.iter().enumerate() {
        let page = page.as_array().unwrap();
        assert!(page.iter().any(|o| o["v"] == format!("{} / {}", n + 1, pages.len())), "page number");
        assert!(page.iter().all(|o| o["y"].as_f64().is_none_or(|y| y < 815.0)));
    }
    let head = app.env().texts.t("en", "paper.sum", &[]);
    let heads = pages.iter().filter(|p| p.as_array().unwrap().iter().any(|o| o["v"] == head && o["b"] == true)).count();
    assert!(heads >= pages.len() - 1);
}

#[test]
fn letterhead_signature_and_watermark() {
    let app = app();
    let [id, ..] = samples(&app);
    assert_eq!(wrong(app.call("paper.picture", &json!({ "id": id, "name": "logo", "data": BASE64_STANDARD.encode(b"GIF89a") }))), "error.picture_type");
    assert_eq!(wrong(app.call("paper.picture", &json!({ "id": id, "name": "logo", "data": "A".repeat(3_000_000) }))), "error.limit_picture");
    call(&app, "paper.picture", json!({ "id": id, "name": "logo", "data": stamp(300, 100) }));
    call(&app, "paper.picture", json!({ "id": id, "name": "sign", "data": stamp(1700, 850) }));
    let p = call(&app, "paper.set", json!({ "id": id, "set": { "head": ["Example Shipping", "1 Sample Road"], "mark": "DRAFT", "sign_height": 40, "sign_side": "right", "sign_pages": "all" } }));
    assert!(p["logo"].as_str().unwrap().starts_with("data:image/png;base64,"));
    for page in p["pages"].as_array().unwrap() {
        let page = page.as_array().unwrap();
        assert_eq!(page[0], json!({ "t": "mark", "v": "DRAFT" }));
        let sign = page.iter().find(|o| o["n"] == "sign").unwrap();
        assert!(sign["h"] == 40.0 && (sign["w"].as_f64().unwrap() - 80.0).abs() < 0.2);
    }
    let body = saved(&app, &json!(id));
    assert!(body.starts_with(b"%PDF-1.4") && body.ends_with(b"%%EOF\n") && body.windows(6).any(|w| w == b"/SMask"));
    let p = call(&app, "paper.clear", json!({ "id": id }));
    assert_eq!((&p["logo"], &p["set"]["head"], &p["set"]["lang"]), (&Value::Null, &json!(["", "", "", ""]), &json!("en")));
}

#[test]
fn every_object_stands_where_the_table_says() {
    let app = app();
    let [id, ..] = samples(&app);
    let body = saved(&app, &json!(id));
    let text = String::from_utf8_lossy(&body);
    let start: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    let table = String::from_utf8_lossy(&body[start..]).into_owned();
    let places: Vec<usize> = table.lines().filter(|l| l.ends_with(" n ")).map(|l| l[..10].parse().unwrap()).collect();
    assert!(places.len() > 15);
    for (n, at) in places.iter().enumerate() {
        assert!(body[*at..].starts_with(format!("{} 0 obj\n", n + 1).as_bytes()));
    }
}

#[test]
fn file_names_have_only_what_a_file_can_be_called() {
    let app = app();
    let id = call(&app, "create", json!({ "set": { "vessel": "../A/B: \"C\"", "voyage": "7*" } }))["calc"]["id"].clone();
    let r = call(&app, "paper.save", json!({ "id": id }));
    assert_eq!(r["name"], "laytime-A-B-C-7.pdf");
    assert!(app.env().data.join(r["file"].as_str().unwrap()).starts_with(app.env().data.join("paper")));
}

#[test]
fn lines_are_broken_by_their_width() {
    assert_eq!(width("Hi", 1000.0, false), 944.0);
    assert_eq!(width("가A", 10.0, false), 16.67);
    for (text, wide) in [("Rain and wind, hatches closed", 60.0), ("비가 와서 해치를 모두 닫았어요", 50.0), ("Donaudampfschifffahrtsgesellschaft", 40.0)] {
        let lines = wrap(text, 8.0, false, wide);
        assert!(lines.len() > 1 && lines.iter().all(|l| width(l, 8.0, false) <= wide), "{lines:?}");
        assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""));
    }
}

#[test]
fn broken_pictures_are_refused() {
    for body in [&b"\x89PNG\r\n\x1a\nxx"[..], b"\xff\xd8\xff\xe0", b"\xff\xd8\xff\xda\0\x02", b""] {
        assert!(pdf::picture(body).is_err());
    }
}

#[test]
fn chinese_letters_beside_a_korean_name_keep_the_chinese_font() {
    let op = |t: &str| pdf::Op::Text { x: 0.0, y: 10.0, size: 9.0, bold: false, side: 'l', text: t.into(), color: "#111" };
    let of = |lang: &str| String::from_utf8_lossy(&pdf::file(&[vec![op("时间 동하항")]], &[], "", lang)).into_owned();
    assert!(of("zh-Hans").contains("/C 9"));
    assert!(!of("ko").contains("/C 9"));
}

#[test]
fn a_closing_mark_does_not_begin_a_line() {
    assert_eq!(wrap("每天每天）", 10.0, false, 45.0), ["每天每", "天）"]);
}
