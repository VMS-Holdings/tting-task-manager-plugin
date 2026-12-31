//! Ideas for the next videos, and other titles and topics for one of them.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

const TOPIC_MAX: usize = 5_000;
const ANGLE_MAX: usize = 1_000;
const TITLES_SENT: usize = 300;
const TRANSCRIPT_MAX: usize = 20_000;
/// Asked for on top, because some are dropped.
const SPARE: usize = 2;

pub const WAYS: [&str; 5] = ["curiosity", "mistake", "hidden", "contrast", "gain"];

const IDEA: &str = "

For each idea:
- `title`: what a viewer sees in a list of videos, worded as a person would say it. One concrete thing and one open question in the viewer's head. It must be a promise the video can keep. Not a category (\"Tips for…\"), no shouting, no empty words such as shocking, ultimate, secret, perfect.
- `topic`: one or two plain sentences on what is shown or done in the video, from the first step to what comes out.
- `angle`: one short phrase on why this viewer would press on it: the feeling or the question behind the title, not a repeat of it. Each one is worded differently (Korean: not all ending in 「~ 마음」).
- `emoji`: one emoji for the subject.
- `seconds`: how long the video should be, 15 to 7200, by what the topic needs.
- `template`: the `id` of the entry of `templates` whose way of telling suits the idea. Different ideas may use different ones. Ids that begin with `s_` are for videos of 60 seconds at most: use them only if the channel or the wish is about short videos.
One person must be able to make each video with what the channel already uses. `have` holds titles the channel has already: do not repeat one or say one again in other words.";

const NEW: &str = "You find the next videos for one person's video channel. Give `count` ideas in `ideas`.
Follow `wish` when it is there. `more_like` are titles the person kept and `less_like` titles they threw away: learn from them what the person wants, without copying them.
Make the ideas differ from each other in subject and in the way of telling, and in how their titles are built: not all questions, not all with a number.";

const MODELLED: &str = "You find the next videos for one person's video channel by borrowing how other videos were told. Give `count` ideas in `ideas`.
`videos` are titles that did well elsewhere. For each idea take one of them, see what makes a person press on it (a number, a doubt about a habit, a loss, a comparison, a deadline), and build the same pull around a different subject that belongs to this channel. `video` is the `n` of that title. Never keep its subject, and never only swap a word. Use as many different videos as there are.
`transcript`, when it is there, shows how that video unfolds: borrow the order, never sentences or claims.
`more_like` are titles the person kept and `less_like` titles they threw away.";

const TITLES: &str = "You write five titles for the same video, each pulling in its own way:
- `curiosity`: leaves out the one thing the viewer now wants to know.
- `mistake`: names something people do wrong, or lose, without noticing.
- `hidden`: hints at the story or the reason behind something everyday.
- `contrast`: puts two things side by side that do not seem to belong together.
- `gain`: says plainly what the viewer can do afterwards.
All five must be true to `topic`: the video does not change. Do not say how it turns out when the input does not. Short enough to be read at a glance, and each built differently from the others and from `title`. No shouting, no empty words such as shocking, ultimate, secret, perfect.";

const RETOPIC: &str = "You move a video idea to another subject. Look at how `title`, `topic` and `angle` are built (the number, the doubt, the comparison, the way the video goes) and build the same around `new_topic`. The title keeps its shape as far as it still sounds natural. Change every detail that belonged to the old subject. A number that counts tries or things may stay.";

fn idea_schema(count: usize, templates: &[(String, String)], videos: usize) -> Value {
    let ids: Vec<&String> = templates.iter().map(|t| &t.0).collect();
    let mut one = json!({ "title": text(TITLE_MAX), "topic": text(600), "angle": text(300), "emoji": text(16), "seconds": { "type": "integer" } });
    if !ids.is_empty() {
        merge(&mut one, json!({ "template": { "type": "string", "enum": ids } }));
    }
    if videos > 0 {
        merge(&mut one, json!({ "video": { "type": "integer", "minimum": 1, "maximum": videos } }));
    }
    object(&json!({ "ideas": list(&object(&one), 1, count) }))
}

pub(super) fn emoji(value: &Value) -> String {
    let first = value.as_str().unwrap_or_default().trim().graphemes(true).next().unwrap_or_default();
    if first.chars().any(|c| c.is_alphabetic() || c.is_ascii_punctuation()) { String::new() } else { first.to_string() }
}

/// A title as it is, or nothing when it is empty or too long: a cut title is not a title.
fn title(value: &Value) -> Option<String> {
    let t = line(value, usize::MAX);
    (!t.is_empty() && t.chars().count() <= TITLE_MAX).then_some(t)
}

fn checked(answer: &Value, count: usize, taken: &[&str], templates: &[(String, String)], videos: usize) -> Out<Vec<Idea>> {
    let rows = answer["ideas"].as_array().ok_or_else(no_ai)?;
    let mut out: Vec<Idea> = Vec::new();
    for row in rows {
        let Some(title) = title(&row["title"]) else { continue };
        if taken.iter().copied().chain(out.iter().map(|i| i.title.as_str())).any(|t| count::same_title(t, &title)) {
            continue;
        }
        out.push(Idea {
            title,
            topic: clip(row["topic"].as_str().unwrap_or_default(), TOPIC_MAX),
            angle: line(&row["angle"], ANGLE_MAX),
            emoji: emoji(&row["emoji"]),
            length: row["seconds"].as_i64().filter(|s| (15..=7200).contains(s)),
            template: row["template"].as_str().filter(|id| templates.iter().any(|t| t.0 == *id)).map(String::from),
            model: row["video"].as_u64().map(|n| n as usize).filter(|n| (1..=videos).contains(n)).map(|n| n - 1),
        });
    }
    out.truncate(count);
    Ok(out)
}

fn common(count: usize, taste: &Taste, templates: &[(String, String)]) -> Value {
    let templates: Vec<Value> = templates.iter().map(|(id, about)| json!({ "id": id, "for": about })).collect();
    let have: Vec<&String> = taste.all.iter().take(TITLES_SENT).collect();
    json!({ "count": count + SPARE, "more_like": taste.kept, "less_like": taste.away, "have": have, "templates": templates })
}

pub fn ideas(app: &App, channel: &Channel, count: usize, wish: &str, taste: &Taste, templates: &[(String, String)]) -> Out<Vec<Idea>> {
    let mut more = common(count, taste, templates);
    merge(&mut more, json!({ "wish": wish.trim() }));
    let answer = ask(app, &system(&format!("{NEW}{IDEA}"), &channel.language), &channel.input(more), &idea_schema(count + SPARE, templates, 0), DRAFT)?;
    let taken: Vec<&str> = taste.all.iter().map(String::as_str).collect();
    checked(&answer, count, &taken, templates, 0)
}

pub fn modelled(app: &App, channel: &Channel, count: usize, videos: &[(String, String)], transcript: &str, taste: &Taste, templates: &[(String, String)]) -> Out<Vec<Idea>> {
    let listed: Vec<Value> = videos.iter().enumerate().map(|(i, v)| json!({ "n": i + 1, "title": v.0, "channel": v.1 })).collect();
    let mut more = common(count, taste, templates);
    merge(&mut more, json!({ "videos": listed, "transcript": clip(transcript, TRANSCRIPT_MAX) }));
    let schema = idea_schema(count + SPARE, templates, videos.len());
    let answer = ask(app, &system(&format!("{MODELLED}{IDEA}"), &channel.language), &channel.input(more), &schema, DRAFT)?;
    let taken: Vec<&str> = taste.all.iter().chain(videos.iter().map(|v| &v.0)).map(String::as_str).collect();
    checked(&answer, count, &taken, templates, videos.len())
}

fn about(title: &str, topic: &str, angle: &str) -> Value {
    json!({ "title": title.trim(), "topic": clip(topic, TOPIC_MAX), "angle": angle.trim() })
}

pub fn titles(app: &App, channel: &Channel, now: &str, topic: &str, angle: &str) -> Out<Vec<(&'static str, String)>> {
    let schema = object(&WAYS.iter().map(|w| (w.to_string(), text(TITLE_MAX))).collect::<Map<_, _>>().into());
    let answer = ask(app, &system(TITLES, &channel.language), &channel.input(about(now, topic, angle)), &schema, QUICK)?;
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for way in WAYS {
        let Some(title) = title(&answer[way]) else { continue };
        if !count::same_title(&title, now) && !out.iter().any(|o| count::same_title(&o.1, &title)) {
            out.push((way, title));
        }
    }
    if out.is_empty() { Err(no_ai()) } else { Ok(out) }
}

pub fn retopic(app: &App, channel: &Channel, now: &str, topic: &str, angle: &str, new_topic: &str) -> Out<(String, String, String)> {
    let mut more = about(now, topic, angle);
    merge(&mut more, json!({ "new_topic": clip(new_topic, TOPIC_MAX) }));
    let schema = object(&json!({ "title": text(TITLE_MAX), "topic": text(600), "angle": text(300) }));
    let answer = ask(app, &system(RETOPIC, &channel.language), &channel.input(more), &schema, QUICK)?;
    let title = title(&answer["title"]).ok_or_else(no_ai)?;
    let or = |key: &str, max: usize, otherwise: &str| Some(clip(answer[key].as_str().unwrap_or_default(), max)).filter(|t| !t.is_empty()).unwrap_or_else(|| otherwise.trim().to_string());
    Ok((title, or("topic", TOPIC_MAX, new_topic), or("angle", ANGLE_MAX, angle)))
}
