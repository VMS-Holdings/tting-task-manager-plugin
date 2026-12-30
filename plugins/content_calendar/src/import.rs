//! A plan kept elsewhere, as rows to check and then as posts. Nothing is saved by reading.
use crate::app::App;
use crate::ask::{self, DATA_ONLY};
use crate::model::{self, Channel, Cx, FILES_MOST, Post, TAGS_MOST, clip, ids, key, line};
use crate::rpc::{Out, Rpc, user};
use crate::undo::Track;
use crate::{channels, dates, files, net, posts, rules, shelf, when};
use base64::Engine;
use chrono::NaiveDate;
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, WINDOWS_1252};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const ROWS_MOST: usize = 100;
const BYTES_MOST: usize = 5 * 1024 * 1024;
const TEXT_MOST: usize = 10_000;
/// Letters of a plan the model reads line by line.
const PLAN_MOST: usize = 8_000;
const COLUMNS_MOST: usize = 40;
const ROLES: [&str; 6] = ["text", "image", "tags", "when", "board", "channel"];

/// What people call each column, without blanks and marks.
const NAMES: [(&str, &[&str]); 6] = [
    ("text", &["text", "post", "posttext", "caption", "content", "body", "message", "copy", "글", "본문", "내용", "게시글", "게시물", "캡션", "문구", "텍스트", "本文", "テキスト", "投稿", "投稿文", "キャプション", "内容", "文案", "正文", "文本", "帖子", "texto", "contenido", "publicación", "publicacion", "mensaje", "leyenda", "texte", "contenu", "publication", "légende", "legende", "conteúdo", "conteudo", "publicação", "publicacao", "mensagem", "legenda"]),
    ("image", &["image", "imageurl", "imagelink", "photo", "picture", "media", "mediaurl", "이미지", "이미지주소", "이미지url", "사진", "사진주소", "그림", "画像", "画像url", "写真", "图片", "图片链接", "图片地址", "配图", "imagen", "urldelaimagen", "foto", "imagem", "urldaimagem", "lienimage", "urldelimage", "visuel"]),
    ("tags", &["tags", "tag", "label", "labels", "topic", "태그", "라벨", "주제", "분류", "タグ", "ラベル", "标签", "主题", "etiqueta", "etiquetas", "étiquette", "étiquettes", "etiquettes", "marcadores"]),
    ("when", &["when", "date", "day", "time", "datetime", "dateandtime", "postingtime", "postingdate", "publishdate", "publishtime", "scheduled", "scheduledat", "scheduledate", "schedule", "날짜", "일자", "일시", "시각", "시간", "게시시각", "게시시간", "게시일", "발행일", "업로드일", "예정일", "日付", "日時", "時間", "時刻", "投稿日", "投稿日時", "公開日", "日期", "时间", "发布时间", "发布日期", "fecha", "hora", "fechayhora", "fechadepublicación", "heure", "dateetheure", "datedepublication", "data", "horário", "horario", "datadepublicação", "dataehora"]),
    ("board", &["board", "boardname", "보드", "보드이름", "ボード", "ボード名", "图板", "画板", "图板名称", "tablero", "nombredeltablero", "tableau", "nomdutableau", "quadro", "pasta", "nomedapasta"]),
    ("channel", &["channel", "channels", "platform", "network", "account", "채널", "플랫폼", "매체", "계정", "チャンネル", "媒体", "アカウント", "渠道", "平台", "频道", "账号", "canal", "red", "redsocial", "plataforma", "cuenta", "réseau", "reseau", "plateforme", "compte", "rede", "conta"]),
];

// ---------- letters and columns ----------

fn share(text: &str, of: impl Fn(char) -> bool) -> f64 {
    let other: Vec<char> = text.chars().filter(|c| !c.is_ascii()).collect();
    other.iter().filter(|c| of(**c)).count() as f64 / other.len().max(1) as f64
}

/// The text of a file, whatever wrote it: UTF-8 or UTF-16, else the one of the older encodings its letters make sense in.
pub fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((by, _)) = Encoding::for_bom(bytes) {
        return by.decode(bytes).0.into_owned();
    }
    let by = |e: &'static Encoding| e.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned());
    if let Some(text) = by(UTF_8) {
        return text;
    }
    let hangul = |t: &String| share(t, |c| ('가'..='힣').contains(&c)) > 0.6;
    let kana = |t: &String| share(t, |c| ('\u{3041}'..='\u{30FF}').contains(&c)) > 0.2;
    // Accented letters stand alone between plain ones; the bytes of East Asian letters come in runs.
    let high = bytes.iter().filter(|b| **b >= 0x80).count();
    let alone = (0..bytes.len()).filter(|i| bytes[*i] >= 0x80 && (*i == 0 || bytes[i - 1] < 0x80) && bytes.get(i + 1).is_none_or(|b| *b < 0x80)).count();
    if alone * 10 > high * 8 && !["ja", "zh-Hans"].contains(&lang) {
        return WINDOWS_1252.decode(bytes).0.into_owned();
    }
    by(EUC_KR).filter(hangul).or_else(|| by(SHIFT_JIS).filter(kana)).or_else(|| by(GB18030)).unwrap_or_else(|| WINDOWS_1252.decode(bytes).0.into_owned())
}

fn bare(name: &str) -> String {
    name.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn role(app: &App, name: &str) -> Option<&'static str> {
    let name = bare(name);
    if name.is_empty() {
        return None;
    }
    // The headers of the example, in any language the screen can have.
    let texts = app.env().texts;
    let ours = |r: &str| crate::LANGS.iter().any(|l| bare(&texts.t(l, &format!("csv.col_{r}"), &[])) == name);
    ROLES.into_iter().find(|r| ours(r)).or_else(|| NAMES.iter().find(|n| n.1.contains(&name.as_str())).map(|n| n.0))
}

/// Records of a table, or None when the text is not one.
fn table(text: &str) -> Option<Vec<Vec<String>>> {
    let read = |mark: u8| -> Vec<Vec<String>> {
        let mut r = csv::ReaderBuilder::new().delimiter(mark).has_headers(false).flexible(true).from_reader(text.as_bytes());
        r.records().flatten().map(|r| r.iter().map(str::to_string).collect::<Vec<_>>()).filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect()
    };
    let even = |rows: &Vec<Vec<String>>| {
        let n = rows.first().map_or(0, Vec::len);
        let same = rows.iter().filter(|r| r.len() == n).count();
        if n >= 2 && rows.len() >= 2 && same * 10 >= rows.len() * 8 { n } else { 0 }
    };
    [b'\t', b',', b';', b'|'].into_iter().map(read).filter(|r| even(r) > 0).max_by_key(even)
}

fn is_link(text: &str) -> bool {
    rules::is_address(text)
}

/// Short and local names of the services. Marks and blanks are left out.
const CALLED: [(&str, &[&str]); 12] = [
    ("x", &["x", "twitter", "tw", "트위터", "엑스", "트윗", "ツイッター", "エックス", "推特"]),
    ("facebook", &["facebook", "fb", "페이스북", "페북", "フェイスブック", "フェイスブックページ", "脸书", "脸谱"]),
    ("instagram", &["instagram", "insta", "ig", "인스타그램", "인스타", "인별", "インスタグラム", "インスタ", "ins", "照片墙"]),
    ("linkedin", &["linkedin", "링크드인", "링딘", "リンクトイン", "领英"]),
    ("google", &["google", "googlebusiness", "googlebusinessprofile", "gbp", "gmb", "구글", "구글비즈니스", "구글지도", "グーグル", "谷歌", "谷歌商家"]),
    ("pinterest", &["pinterest", "핀터레스트", "핀터", "ピンタレスト", "缤趣"]),
    ("tiktok", &["tiktok", "tt", "틱톡", "ティックトック", "抖音"]),
    ("mastodon", &["mastodon", "masto", "마스토돈", "マストドン", "长毛象"]),
    ("youtube", &["youtube", "yt", "shorts", "youtubeshorts", "유튜브", "유툽", "유튭", "쇼츠", "유튜브쇼츠", "ユーチューブ", "ようつべ", "油管"]),
    ("threads", &["threads", "스레드", "쓰레드", "쓰레즈", "スレッズ", "串文"]),
    ("bluesky", &["bluesky", "bsky", "블루스카이", "블스", "ブルースカイ", "ブルスカ", "蓝天"]),
    ("substack", &["substack", "서브스택", "섭스택", "サブスタック"]),
];

/// The channels a cell such as `인스타, 페북` means, and whether each part of it was understood.
fn meant(all: &[Channel], app: &App, said: &str) -> (Vec<i64>, bool) {
    if let Some(one) = which(all, app, said) {
        return (vec![one], true);
    }
    let parts: Vec<&str> = said.split([',', '/', '+', '&', ';', '·', '、', '，']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut found = vec![];
    for id in parts.iter().filter_map(|p| which(all, app, p)) {
        if !found.contains(&id) {
            found.push(id);
        }
    }
    let known = !parts.is_empty() && parts.iter().all(|p| which(all, app, p).is_some());
    (found, known)
}

/// `인스타 - 새 접시` or `[인스타] 새 접시` as what it says about the channel and the text.
fn channel_and_text<'a>(r: &Reader, text: &'a str) -> Option<(&'a str, &'a str)> {
    let means = |said: &str| said.chars().count() <= 60 && meant(&r.channels, r.app, said).1 || said.split([',', '/', '+', '&', '、', '，']).all(|p| CALLED.iter().any(|c| c.1.contains(&bare(p).as_str())));
    let text = text.trim();
    for (open, close) in [('[', ']'), ('(', ')'), ('【', '】')] {
        if let Some((said, rest)) = text.strip_prefix(open).and_then(|t| t.split_once(close))
            && means(said)
        {
            return Some((said, rest.trim_start_matches(|c: char| c.is_whitespace() || ":|-—–".contains(c))));
        }
    }
    let at = text.char_indices().take(60).find(|(i, c)| *i > 0 && ":|-—–：".contains(*c))?.0;
    let (said, rest) = (text[..at].trim(), text[at..].trim_start_matches(|c: char| c.is_whitespace() || ":|-—–：".contains(c)));
    (!rest.is_empty() && means(said)).then_some((said, rest))
}

/// The channel a word of the plan means: by its name, else by its service when there is only one.
fn which(all: &[Channel], app: &App, said: &str) -> Option<i64> {
    let low = said.trim().trim_start_matches('@').to_lowercase();
    if low.is_empty() {
        return None;
    }
    if let Some(c) = all.iter().find(|c| c.name.trim_start_matches('@').to_lowercase() == low) {
        return Some(c.id);
    }
    let texts = app.env().texts;
    let of: Vec<&Channel> = all.iter().filter(|c| c.service == low || texts.t("en", &format!("service.{}", c.service), &[]).to_lowercase() == low || CALLED.iter().any(|(s, names)| c.service == *s && names.contains(&bare(&low).as_str()))).collect();
    if let [one] = of[..] { Some(one.id) } else { None }
}

struct Reader<'a> {
    app: &'a App,
    lang: String,
    today: NaiveDate,
    channels: Vec<Channel>,
}

#[derive(Default)]
struct Cells {
    text: String,
    image: String,
    tags: Vec<String>,
    when: String,
    board: String,
    channel: String,
}

impl Reader<'_> {
    fn row(&self, c: Cells, mut check: Vec<&str>, guess: (&str, &str)) -> Value {
        let mut found = if c.when.trim().is_empty() { None } else { dates::read(&c.when, &self.lang, self.today) };
        let (mut date, mut time) = found.take().map_or((None, None), |w| {
            check.extend(w.check);
            (w.date, w.time)
        });
        let mut guessed = check.contains(&"date");
        if date.is_none() && !c.when.trim().is_empty() {
            guessed = true;
            // What the model made of words like "next Tuesday" is only a guess.
            date = when::read_date(guess.0).filter(|d| *d >= self.today);
            time = time.or_else(|| when::read_time(guess.1));
            check.push("date");
        }
        let said = !c.when.trim().is_empty();
        let no_time = check.contains(&"time") && time.is_none();
        let unread = said && (date.is_none() || no_time);
        if date.is_some() && time.is_none() {
            time = chrono::NaiveTime::from_hms_opt(12, 0, 0);
        }
        let (channels, known) = meant(&self.channels, self.app, &c.channel);
        if !known && !c.channel.trim().is_empty() {
            check.push("channel");
        }
        let image = c.image.trim();
        if !image.is_empty() && !is_link(image) {
            check.push("image");
        }
        let mut seen = vec![];
        check.retain(|k| !seen.contains(k) && { seen.push(*k); true });
        // Why each of them should be looked at: the screen has a sentence for every word.
        let why: Map<String, Value> = check
            .iter()
            .map(|k| {
                let why = match *k {
                    "date" if date.is_none() => "date_unread",
                    "date" if guessed => "date_guess",
                    "date" => "date_span",
                    "time" if no_time => "time_unread",
                    "time" => "time_half",
                    k => k,
                };
                (k.to_string(), json!(why))
            })
            .collect();
        json!({
            "text": clip(c.text.trim(), TEXT_MOST), "image": clip(image, 2000), "tags": c.tags, "date": date.map(when::date_text), "time": date.and(time).map(when::time_text),
            "channels": channels, "said": { "channel": line(&c.channel, 40), "when": line(&c.when, 40) }, "board": line(&c.board, 100), "check": check, "why": why, "unread": unread,
        })
    }
}

fn split_tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in text.split([',', ';', '#', '、', '，', '|', '/', '\n']).map(|t| line(t, 40)).filter(|t| !t.is_empty()) {
        if !out.contains(&t) && out.len() < TAGS_MOST {
            out.push(t);
        }
    }
    out
}

fn table_rows(r: &Reader, rows: &[Vec<String>], map: &[Option<&'static str>]) -> Vec<Value> {
    let cell = |row: &Vec<String>, role: &str| {
        let of = map.iter().enumerate().filter(|(_, m)| **m == Some(role)).filter_map(|(i, _)| row.get(i)).map(|c| c.trim()).filter(|c| !c.is_empty());
        of.collect::<Vec<_>>().join(if role == "text" { "\n\n" } else if role == "tags" { "," } else { " " })
    };
    let of = |row| Cells { text: cell(row, "text"), image: cell(row, "image"), tags: split_tags(&cell(row, "tags")), when: cell(row, "when"), board: cell(row, "board"), channel: cell(row, "channel") };
    rows.iter().map(|row| r.row(of(row), vec![], ("", ""))).filter(|v| v["text"] != "" || v["image"] != "").collect()
}

// ---------- the model ----------

fn columns_by_model(app: &App, head: &[String], rows: &[Vec<String>]) -> Option<Vec<Option<&'static str>>> {
    let system = format!(
        "You match the columns of someone's content plan. {DATA_ONLY}
`columns` lists each column with its name and a few cells. For every column, in order, say what it holds:
`text` the words of the post, `image` the address of a picture, `tags` labels, `when` the day or time to post it, `board` the name of a board, `channel` the social network or account, `none` anything else such as a number, a status, an owner or a memo.
At most one column is `text`. A day and a time in two columns are both `when`."
    );
    let some = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|c| clip(c, 120)).filter(|c| !c.trim().is_empty()).take(4).collect::<Vec<_>>();
    let input = json!({ "columns": head.iter().enumerate().map(|(i, n)| json!({ "name": clip(n, 80), "cells": some(i) })).collect::<Vec<_>>() });
    let kinds = json!({ "type": "string", "enum": ["text", "image", "tags", "when", "board", "channel", "none"] });
    let schema = ask::object(json!({ "columns": { "type": "array", "items": kinds, "maxItems": COLUMNS_MOST } }));
    let said = ask::model(app, &system, &input, &schema, 60)?;
    let said = said["columns"].as_array().filter(|c| c.len() == head.len())?.iter().map(|c| ROLES.into_iter().find(|r| c == r)).collect::<Vec<_>>();
    said.contains(&Some("text")).then_some(said)
}

fn squeeze(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

fn lines_by_model(r: &Reader, text: &str) -> Option<Vec<Value>> {
    let system = format!(
        "You copy a content plan written as free text into rows, one for each post. {DATA_ONLY}
`plan` is the text, `today` the day it is read, `channels` the person's channels, `language` the language of the screen.
- `text`: the words to post, copied exactly from the plan without the day, the channel and the bullet. Never reword, shorten or add.
- `when`: the day and time exactly as written for it in the plan, or empty. A heading with a day counts for the lines under it.
- `date` and `time`: the same as YYYY-MM-DD and HH:mm, or empty when it is not clear. Never make one up.
- `channel`: the network or account as written, or empty. `tags`: labels as written, or none.
Leave out titles, headings and notes that are no post. At most {ROWS_MOST} rows, in the order of the plan."
    );
    let text_field = || json!({ "type": "string" });
    let row = ask::object(json!({ "text": text_field(), "when": text_field(), "date": text_field(), "time": text_field(), "channel": text_field(), "tags": { "type": "array", "items": { "type": "string" } } }));
    let schema = ask::object(json!({ "rows": { "type": "array", "items": row, "maxItems": ROWS_MOST } }));
    let names: Vec<String> = r.channels.iter().map(|c| format!("{} ({})", c.name, c.service)).collect();
    let input = json!({ "plan": text, "today": when::date_text(r.today), "channels": names, "language": r.lang });
    let said = ask::model(r.app, &system, &input, &schema, ask::LONG)?;
    let source = squeeze(text);
    let rows = said["rows"].as_array()?.iter().take(ROWS_MOST).filter_map(|v| {
        let of = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
        let (text, when) = (of("text"), of("when"));
        if text.is_empty() {
            return None;
        }
        let mut check = vec![];
        if !source.contains(&squeeze(&text)) {
            check.push("text");
        }
        if !when.is_empty() && !source.contains(&squeeze(&when)) {
            check.push("date");
        }
        let tags = v["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).flat_map(split_tags).take(TAGS_MOST).collect();
        let mut channel = of("channel");
        let mut text = text;
        if let Some((said, rest)) = channel_and_text(r, &text).map(|(a, b)| (a.to_string(), b.to_string())) {
            (channel, text) = (said, rest);
        }
        Some(r.row(Cells { text, when, channel, tags, ..Cells::default() }, check, (&of("date"), &of("time"))))
    });
    let rows: Vec<Value> = rows.collect();
    (!rows.is_empty()).then_some(rows)
}

// ---------- without the model ----------

/// `1/5 (Tue) 19:00 Bread class` as its day and its text.
fn day_and_text<'a>(r: &Reader, line: &'a str) -> (&'a str, &'a str) {
    let mut cuts: Vec<usize> = line.char_indices().take(48).filter(|(_, c)| c.is_whitespace() || ":|-—–,".contains(*c)).map(|(i, _)| i).collect();
    if line.chars().count() <= 48 {
        cuts.push(line.len());
    }
    for at in cuts.into_iter().rev() {
        if dates::read(&line[..at], &r.lang, r.today).is_some_and(|w| !w.loose) {
            return (&line[..at], line[at..].trim_start_matches(|c: char| c.is_whitespace() || ":|-—–,".contains(c)));
        }
    }
    ("", line)
}

pub fn without_bullet(line: &str) -> &str {
    let line = line.trim();
    let marked = line.strip_prefix(['-', '*', '•', '·', '–', '▪', '●', '○', '☐', '✔', '✅']).filter(|r| r.starts_with(char::is_whitespace) || !line.starts_with(['-', '*']));
    let number = line.find(|c: char| !c.is_ascii_digit()).filter(|n| (1..=3).contains(n)).and_then(|n| line[n..].strip_prefix(['.', ')']).filter(|r| r.starts_with(char::is_whitespace)));
    marked.or(number).unwrap_or(line).trim_start().trim_start_matches("[ ]").trim_start_matches("[x]").trim()
}

fn lines_by_rules(r: &Reader, text: &str) -> Vec<Value> {
    let mut day = String::new();
    let mut out = vec![];
    for l in text.lines().map(without_bullet).filter(|l| !l.is_empty()) {
        let (when, rest) = day_and_text(r, l);
        if rest.is_empty() {
            // A day on a line of its own is for the lines under it.
            day = when.into();
            continue;
        }
        let when = if when.is_empty() { &day } else { when };
        let (channel, rest) = channel_and_text(r, rest).unwrap_or(("", rest));
        out.push(r.row(Cells { text: rest.into(), when: when.into(), channel: channel.into(), ..Cells::default() }, vec![], ("", "")));
    }
    out
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let text = match (args["data"].as_str(), args["path"].as_str()) {
        (Some(data), _) => {
            let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("error.failed"))?;
            decode(&bytes, &env.lang)
        }
        (None, Some(path)) => {
            let path = files::dropped(app, path)?;
            if path.metadata().map_or(0, |m| m.len()) > BYTES_MOST as u64 * 2 {
                return Err(user("error.too_long"));
            }
            decode(&std::fs::read(path).map_err(|_| user("error.file_missing"))?, &env.lang)
        }
        _ => args["text"].as_str().unwrap_or_default().to_string(),
    };
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.len() > BYTES_MOST {
        return Err(user("error.too_long"));
    }
    let (today, channels) = app.read(|cx| Ok((when::local(cx.now, cx.tz).date(), model::channels(cx)?)))?;
    let r = Reader { app, lang: env.lang, today, channels };
    let single = || {
        let head = text.lines().next().map(str::trim).filter(|h| role(app, h) == Some("text"))?;
        let mut all = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(text.as_bytes());
        let rows: Vec<Vec<String>> = all.records().flatten().map(|r| vec![r.iter().collect::<Vec<_>>().join(",")]).collect();
        (rows.len() > 1 && !head.is_empty()).then_some(rows)
    };
    let done = |by: &str, mut rows: Vec<Value>, over: usize, columns: Value| {
        let left = over + rows.len().saturating_sub(ROWS_MOST);
        rows.truncate(ROWS_MOST);
        Ok(json!({ "by": by, "rows": rows, "left_out": left, "columns": columns }))
    };
    let Some(mut rows) = table(&text).or_else(single) else {
        let by_model = if text.chars().count() <= PLAN_MOST { lines_by_model(&r, &text) } else { None };
        return match by_model {
            Some(rows) => done("model", rows, 0, Value::Null),
            None => done("rules", lines_by_rules(&r, &text), 0, Value::Null),
        };
    };
    let first = rows[0].clone();
    let is_head = !first.iter().any(|c| is_link(c.trim()) || dates::read(c, &r.lang, today).is_some_and(|w| !w.loose));
    if is_head {
        rows.remove(0);
    }
    let wide = first.len().min(COLUMNS_MOST);
    let head: Vec<String> = if is_head { first[..wide].to_vec() } else { vec![String::new(); wide] };
    let mut named: Vec<Option<&'static str>> = vec![];
    for name in &head {
        // Days and times can be in two columns, the rest only in one.
        let found = role(app, name).filter(|r| *r == "when" || !named.contains(&Some(*r)));
        named.push(found);
    }
    let (by, map) = if let Some(asked) = args["map"].as_array() {
        ("columns", (0..wide).map(|i| asked.get(i).and_then(|a| ROLES.into_iter().find(|r| a == r))).collect())
    } else if named.contains(&Some("text")) && named.iter().zip(&head).all(|(r, n)| r.is_some() || n.trim().is_empty()) {
        ("columns", named)
    } else if let Some(map) = columns_by_model(app, &head, &rows) {
        ("model", map)
    } else {
        ("rules", named)
    };
    let example = |i: usize| rows.iter().filter_map(|r| r.get(i)).find(|c| !c.trim().is_empty()).map(|c| line(c, 60)).unwrap_or_default();
    let columns = head.iter().enumerate().map(|(i, name)| json!({ "name": line(name, 60), "as": map[i], "example": example(i) })).collect();
    let over = rows.len().saturating_sub(ROWS_MOST);
    rows.truncate(ROWS_MOST);
    done(by, table_rows(&r, &rows, &map), over, columns)
}

// ---------- putting them in ----------

/// Pictures by their address, read together. One that does not come is left out.
fn pictures(app: &App, rows: &[&Value]) -> HashMap<String, (PathBuf, &'static str, &'static str)> {
    let mut urls: Vec<&str> = rows.iter().filter_map(|r| r["image"].as_str()).map(str::trim).filter(|u| !u.is_empty()).collect();
    urls.sort_unstable();
    urls.dedup();
    let until = Instant::now() + Duration::from_secs(80);
    let tmp = app.env().data.join("tmp");
    let _ = std::fs::create_dir_all(&tmp);
    let bring = |url: &str| {
        let left = until.saturating_duration_since(Instant::now()).min(net::WAIT);
        let page = net::get(url, files::IMAGE_MOST, left, app.reach).ok()?;
        let (ext, mime) = files::image_type(&page.body)?;
        let path = tmp.join(format!("img-{}", key()));
        std::fs::write(&path, page.body).ok()?;
        Some((path, ext, mime))
    };
    let mut got = HashMap::new();
    for some in urls.chunks(8) {
        std::thread::scope(|s| {
            let jobs: Vec<_> = some.iter().map(|u| (*u, s.spawn(|| bring(u)))).collect();
            for (url, job) in jobs {
                if let Ok(Some(file)) = job.join() {
                    got.insert(url.to_string(), file);
                }
            }
        });
    }
    got
}

fn tags_of(cx: &Cx, row: &Value, new: &mut Vec<String>, t: &mut Track) -> Out<Vec<i64>> {
    let mut out = vec![];
    for name in row["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|n| line(n, 40)).filter(|n| !n.is_empty()).take(TAGS_MOST) {
        let id = match shelf::tag_id(cx, &name)? {
            Some(id) => id,
            None => {
                let Ok(made) = shelf::tag_save(cx, &json!({ "name": name })) else { continue };
                let id = made["id"].as_i64().unwrap_or(0);
                t.made("tags", id);
                new.push(name);
                id
            }
        };
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// The channels of this row alone. None means the ones chosen for all.
fn own_channels(row: &Value) -> Vec<i64> {
    let own = ids(&row["channels"]);
    if own.is_empty() { row["channel"].as_i64().into_iter().collect() } else { own }
}

pub fn apply(app: &App, args: &Value) -> Rpc {
    let asked = args["rows"].as_array().cloned().unwrap_or_default();
    let has = |r: &&Value, k: &str| r[k].as_str().is_some_and(|t| !t.trim().is_empty());
    let rows: Vec<&Value> = asked.iter().filter(|r| has(r, "text") || has(r, "image")).take(ROWS_MOST).collect();
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    let to_schedule = args["how"] != "draft";
    let chosen = ids(&args["channels"]);
    app.read(|cx| {
        let known = model::known(cx, "channels", &chosen)?;
        let each = rows.iter().all(|r| !own_channels(r).is_empty());
        if known.is_empty() && !each && to_schedule { Err(user("error.no_channel")) } else { Ok(()) }
    })?;
    let brought = pictures(app, &rows);
    app.write(|cx| {
        let all = model::channels(cx)?;
        let mut t = Track::default();
        let (mut n, mut drafts, mut no_image, mut new_tags) = (0, 0, 0, vec![]);
        let mut kept: HashMap<&str, i64> = HashMap::new();
        for row in &rows {
            let tags = tags_of(cx, row, &mut new_tags, &mut t)?;
            let image = row["image"].as_str().unwrap_or_default().trim();
            let mut list = vec![];
            if let Some(id) = kept.get(image) {
                list.push(*id);
            } else if let Some((path, ext, mime)) = brought.get(image) {
                let name = image.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).unwrap_or_default();
                let name = name.rsplit_once('.').map_or(name, |n| n.0);
                let id = files::keep(cx, &cx.env.data, &format!("{}.{ext}", if name.is_empty() { "image" } else { name }), mime, &Value::Null, |to| std::fs::rename(path, to))?;
                kept.insert(image, id);
                list.push(id);
            } else if !image.is_empty() {
                no_image += 1;
            }
            list.truncate(FILES_MOST);
            let text = clip(row["text"].as_str().unwrap_or_default().trim(), TEXT_MOST);
            let own = own_channels(row);
            let into: Vec<&Channel> = all.iter().filter(|c| if own.is_empty() { &chosen } else { &own }.contains(&c.id)).collect();
            let unread = row["unread"] == true;
            if text.is_empty() && list.is_empty() {
                continue;
            }
            let mut variants: Vec<model::Variant> = into
                .iter()
                .map(|c| {
                    let mut v = channels::say(c, &text);
                    v.files = list.clone();
                    if let Some(board) = row["board"].as_str().filter(|b| !b.trim().is_empty() && c.service == "pinterest") {
                        v.extra.insert("board".into(), json!(line(board, 100)));
                    }
                    v
                })
                .collect();
            if variants.is_empty() {
                variants.push(model::Variant { parts: vec![text], files: list, ..Default::default() });
            }
            let at = posts::read_at(cx, &row["date"], &row["time"])?;
            let base = Post { tags, at, ..Post::draft(cx.now, vec![]) };
            if !to_schedule {
                let mut p = Post { variants, ..base };
                t.made("posts", p.insert(cx)?);
                (n, drafts) = (n + 1, drafts + 1);
                continue;
            }
            for v in variants {
                let ch = v.channel.and_then(|id| into.iter().find(|c| c.id == id));
                let ready = ch.is_some() && posts::is_ready(cx, &v)?;
                let mut p = Post { variants: vec![v], ..base.clone() };
                let open = match ch {
                    Some(ch) if ready && at.is_none() && !unread => posts::free(cx, ch, 0)?.first().copied(),
                    _ => None,
                };
                if let Some(slot) = open {
                    (p.at, p.mode) = (Some(slot), "slot".into());
                }
                if ready && !unread && p.at.is_some_and(|at| at > cx.now) {
                    p.status = "scheduled".into();
                } else {
                    drafts += 1;
                }
                t.made("posts", p.insert(cx)?);
                n += 1;
            }
        }
        Ok(json!({ "n": n, "drafts": drafts, "no_image": no_image, "new_tags": new_tags, "undo": t.save(cx, cx.now)? }))
    })
}

/// A small table to fill in, with the headers in the person's language. The mark at its start tells spreadsheets it is UTF-8.
pub fn example(app: &App) -> Rpc {
    let made = app.read(|cx| {
        let day = when::local(cx.now, cx.tz).date() + chrono::Days::new(7);
        let mut w = csv::Writer::from_writer(vec![]);
        let head = ["text", "image", "tags", "when", "board"].map(|c| cx.t(&format!("csv.col_{c}")));
        let rows = [
            [cx.t("sample.post.cold_butter.text"), "https://example.com/photo.jpg".into(), cx.t("sample.tag.tip"), format!("{} 19:00", when::date_text(day)), String::new()],
            [cx.t("sample.post.flour_ask.text"), String::new(), format!("{}, {}", cx.t("sample.tag.ask"), cx.t("sample.tag.class")), String::new(), cx.t("sample.tag.recipe")],
        ];
        for row in [head].iter().chain(&rows) {
            w.write_record(row).map_err(|_| user("error.failed"))?;
        }
        w.into_inner().map_err(|_| user("error.failed"))
    })?;
    let file = format!("out/{}/content-calendar.csv", key());
    let path = app.env().data.join(&file);
    let write = || {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, [b"\xef\xbb\xbf".as_slice(), &made].concat()).ok()
    };
    write().ok_or_else(|| user("error.storage"))?;
    Ok(json!({ "file": file }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Reach;
    use crate::rpc::lock;
    use crate::tests::{answers, call, card, channel, fails, mwf, seoul, silent};

    #[test]
    fn reads_older_encodings() {
        let of = |e: &'static Encoding, t: &str| e.encode(t).0.into_owned();
        for (e, text, lang) in [
            (EUC_KR, "글,날짜\n봄 신상 식빵,1/5", "ko"),
            (SHIFT_JIS, "本文,日付\n春のパンを焼きました,1/5", "ja"),
            (GB18030, "正文,日期\n春天的新面包,1/5", "zh-Hans"),
            (WINDOWS_1252, "Texte,Date\nBrioche de Noël à partager,5/1", "fr"),
            (EUC_KR, "봄 신상", "en"),
            (UTF_8, "é글", "ko"),
        ] {
            assert_eq!(decode(&of(e, text), lang), text, "{}", e.name());
        }
        assert_eq!(decode(b"\xff\xfea\0,\0", "en"), "a,");
        assert_eq!(decode("\u{feff}글".as_bytes(), "ko"), "글");
    }

    #[test]
    fn reads_a_table_with_known_columns() {
        let app = seoul();
        silent(&app);
        let ch = channel(&app, "pinterest", "@bread", json!([]));
        let text = "Text,Image URL,Tags,Posting time,Board name,Channel\n\"첫 줄, 쉼표\n둘째 \"\"줄\"\"\",https://e.com/a.jpg,\"빵, 팁\",2027-01-05 19:00,겨울,bread\n둘,x,,1/5 7:00,,other\n,,,,,\n";
        let got = call(&app, "import.read", json!({ "data": base64::engine::general_purpose::STANDARD.encode(text) }));
        assert_eq!((&got["by"], got["rows"].as_array().unwrap().len(), &got["left_out"]), (&json!("columns"), 2, &json!(0)));
        assert_eq!(got["rows"][0], json!({ "text": "첫 줄, 쉼표\n둘째 \"줄\"", "image": "https://e.com/a.jpg", "tags": ["빵", "팁"], "date": "2027-01-05", "time": "19:00", "channels": [ch], "said": { "channel": "bread", "when": "2027-01-05 19:00" }, "board": "겨울", "check": [], "why": {}, "unread": false }));
        assert_eq!((&got["rows"][1]["time"], &got["rows"][1]["check"]), (&json!("07:00"), &json!(["time", "channel", "image"])));
        std::fs::create_dir_all(app.env().data.join("drops/a")).unwrap();
        std::fs::write(app.env().data.join("drops/a/plan.csv"), text).unwrap();
        assert_eq!(call(&app, "import.read", json!({ "path": "drops/a/plan.csv" })), got);
        assert!(app.call("import.read", &json!({ "path": "drops/../content_calendar.sqlite" })).is_err());
        let two = call(&app, "import.read", json!({ "text": "날짜\t시간\t본문\n1/5\t19:00\t글\n" }));
        assert_eq!((&two["by"], &two["rows"][0]["time"]), (&json!("columns"), &json!("19:00")));
        let many = format!("text,date\n{}", "a,1/5\n".repeat(103));
        assert_eq!(call(&app, "import.read", json!({ "text": many }))["left_out"], 3);
        let ours = std::fs::read(app.env().data.join(call(&app, "import.example", json!({}))["file"].as_str().unwrap())).unwrap();
        let ours = call(&app, "import.read", json!({ "data": base64::engine::general_purpose::STANDARD.encode(ours) }));
        assert_eq!((&ours["by"], ours["rows"].as_array().unwrap().len(), &ours["rows"][0]["check"]), (&json!("columns"), 2, &json!([])));
    }

    #[test]
    fn asks_the_model_about_strange_columns_and_the_person_without_it() {
        let app = seoul();
        silent(&app);
        let text = "번호,무엇을,언제\n1,식빵 소식,1/5\n2,쿠키 소식,2/30\n";
        let got = call(&app, "import.read", json!({ "text": text }));
        assert_eq!((&got["by"], &got["rows"], &got["columns"][1]), (&json!("rules"), &json!([]), &json!({ "name": "무엇을", "as": null, "example": "식빵 소식" })));
        let got = call(&app, "import.read", json!({ "text": text, "map": [null, "text", "when"] }));
        assert_eq!((&got["rows"][0]["date"], &got["rows"][1]["date"], &got["rows"][1]["check"]), (&json!("2027-01-05"), &Value::Null, &json!(["date"])));
        answers(&app, json!({ "columns": ["none", "text", "when"] }));
        let got = call(&app, "import.read", json!({ "text": text }));
        assert_eq!((&got["by"], &got["rows"][0]["text"], &got["columns"][2]["as"]), (&json!("model"), &json!("식빵 소식"), &json!("when")));
    }

    #[test]
    fn reads_a_plan_that_is_no_table() {
        let app = seoul();
        silent(&app);
        let plan = "1/5 (화) 19:00 식빵 수업 소식\n- 1월 7일: 쿠키, 버터, 설탕 이야기\n\n2월 1일\n* 묵은 빵 살리기";
        let got = call(&app, "import.read", json!({ "text": plan }));
        let rows: Vec<String> = got["rows"].as_array().unwrap().iter().map(|r| format!("{} {} {}", r["date"].as_str().unwrap(), r["time"].as_str().unwrap(), r["text"].as_str().unwrap())).collect();
        assert_eq!(rows, ["2027-01-05 19:00 식빵 수업 소식", "2027-01-07 12:00 쿠키, 버터, 설탕 이야기", "2027-02-01 12:00 묵은 빵 살리기"]);
        assert_eq!((&got["by"], &got["columns"]), (&json!("rules"), &Value::Null));
        let row = |text: &str, when: &str, date: &str| json!({ "text": text, "when": when, "date": date, "time": "", "channel": "", "tags": [] });
        answers(&app, json!({ "rows": [row("식빵 수업 소식", "1/5 (화) 19:00", "2030-01-01"), row("지어낸 글", "다음 주", "2027-01-08")] }));
        let got = call(&app, "import.read", json!({ "text": plan }));
        assert_eq!((&got["by"], &got["rows"][0]["date"], &got["rows"][0]["check"]), (&json!("model"), &json!("2027-01-05"), &json!([])));
        assert_eq!((&got["rows"][1]["date"], &got["rows"][1]["check"]), (&json!("2027-01-08"), &json!(["text", "date"])));
    }

    #[test]
    fn reads_the_channel_of_each_line() {
        let app = seoul();
        silent(&app);
        let (ig, yt) = (channel(&app, "instagram", "dough", json!([])), channel(&app, "youtube", "class", json!([])));
        let read = |text: &str| call(&app, "import.read", json!({ "text": text }))["rows"].clone();
        let rows = read("1/8 저녁 7시 인스타 - 신상 접시 티저\n1/9 [유튜브, 인스타] 가마 여는 날\n1/10 페북: 휴무 안내\n1/11 오늘의 메뉴: 식빵");
        let of = |n: usize| (rows[n]["text"].as_str().unwrap().to_string(), rows[n]["channels"].clone(), rows[n]["check"].clone());
        assert_eq!(of(0), ("신상 접시 티저".into(), json!([ig]), json!([])));
        assert_eq!(rows[0]["time"], "19:00");
        assert_eq!(of(1), ("가마 여는 날".into(), json!([yt, ig]), json!([])));
        assert_eq!(of(2), ("휴무 안내".into(), json!([]), json!(["channel"])));
        assert_eq!(of(3), ("오늘의 메뉴: 식빵".into(), json!([]), json!([])));
        let row = json!({ "text": "신상 접시 티저", "when": "1/8 저녁 7시", "date": "2027-01-08", "time": "19:00", "channel": "인스타", "tags": [] });
        answers(&app, json!({ "rows": [row] }));
        assert_eq!(read("1/8 저녁 7시 인스타 - 신상 접시 티저")[0]["channels"], json!([ig]));
    }

    #[test]
    fn keeps_what_it_could_not_read_among_the_drafts() {
        let app = seoul();
        silent(&app);
        let x = channel(&app, "x", "a", mwf(&["17:00"]));
        let got = call(&app, "import.read", json!({ "text": "Text,Posting Time\none,2027-01-20 10:00\nopen,\nbad,2027-13-45 99:00\nhalf,2027-01-21 99:00\n" }));
        let seen: Vec<_> = got["rows"].as_array().unwrap().iter().map(|r| (r["check"].clone(), r["unread"].clone())).collect();
        assert_eq!(seen, [(json!([]), json!(false)), (json!([]), json!(false)), (json!(["time", "date"]), json!(true)), (json!(["time"]), json!(true))]);
        assert_eq!((&got["rows"][2]["why"]["date"], &got["rows"][3]["why"]["time"]), (&json!("date_unread"), &json!("time_unread")));
        let done = call(&app, "import.apply", json!({ "rows": got["rows"], "channels": [x], "how": "schedule" }));
        assert_eq!((&done["n"], &done["drafts"]), (&json!(4), &json!(2)));
        let state = call(&app, "state", json!({}));
        let of = |text: &str| state["posts"].as_array().unwrap().iter().find(|p| p["text"] == text).unwrap().clone();
        assert_eq!((&of("bad")["status"], &of("bad")["date"], &of("open")["mode"], &of("half")["status"]), (&json!("draft"), &Value::Null, &json!("slot"), &json!("draft")));
    }

    #[test]
    fn puts_rows_on_the_schedule_or_among_the_drafts() {
        let mut app = seoul();
        let png = String::from("GIF89a-not-really");
        let base = crate::feeds::tests::serve(vec![("/a.gif", "image/gif", png), ("/b.gif", "text/html", "<html>".into())]);
        std::sync::Arc::get_mut(&mut app).unwrap().reach = Reach::Anywhere;
        let (x, plain) = (channel(&app, "x", "a", mwf(&["17:00"])), channel(&app, "x", "b", json!([])));
        let row = |text: &str, date: Value, image: &str| json!({ "text": text, "image": image, "tags": ["새것"], "date": date, "time": if date.is_null() { Value::Null } else { json!("09:00") }, "channel": null, "board": "" });
        let rows = json!([row("dated", json!("2027-01-05"), &format!("{base}/a.gif")), row("open", Value::Null, &format!("{base}/b.gif")), row("past", json!("2026-12-01"), ""), row(&"a".repeat(300), json!("2027-01-06"), "")]);
        assert_eq!(fails(&app, "import.apply", json!({ "rows": rows, "channels": [], "how": "schedule" })), "error.no_channel");
        let done = call(&app, "import.apply", json!({ "rows": rows, "channels": [x, plain], "how": "schedule" }));
        assert_eq!((&done["n"], &done["drafts"], &done["no_image"], &done["new_tags"]), (&json!(8), &json!(5), &json!(1), &json!(["새것"])));
        let state = call(&app, "state", json!({}));
        let of = |text: &str, ch: i64| state["posts"].as_array().unwrap().iter().find(|p| p["text"] == text && p["channels"][0] == ch).unwrap().clone();
        assert_eq!((&of("open", x)["time"], &of("open", x)["mode"], &of("open", plain)["date"]), (&json!("17:00"), &json!("slot"), &Value::Null));
        assert_eq!((&of("past", x)["overdue"], &of("dated", x)["files_n"]), (&json!(true), &json!(1)));
        call(&app, "undo", json!({ "token": done["undo"] }));
        let state = call(&app, "state", json!({}));
        assert_eq!((state["posts"].as_array().unwrap().len(), state["tags"].as_array().unwrap().len()), (0, 0));
        let done = call(&app, "import.apply", json!({ "rows": [row("d", json!("2027-01-05"), "")], "channels": [x, plain], "how": "draft" }));
        assert_eq!((&done["n"], &done["drafts"]), (&json!(1), &json!(1)));
        let id = call(&app, "state", json!({}))["posts"][0]["id"].as_i64().unwrap();
        assert_eq!(card(&app, id)["channels"], json!([x, plain]));
        assert!(lock(&app.host.stand_in).is_none());
    }
}
