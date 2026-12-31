//! From an idea to an outline: the questions before it, what to look up, the facts of a long source, the outline and the openings.
use super::*;

const POINT_MAX: usize = 300;
const FACTS_MAX: usize = 4_000;
const SIFT_HEAD: usize = 45_000;

pub const HOOKS: [&str; 3] = ["question", "story", "fact"];

const QUESTIONS: &str = "You are about to help a person write the script of a video, and you ask them four short questions first. Ask for what only they know and the script cannot do without: what they saw, did or found out about this very topic, an example of their own, what they think where others disagree, what the viewer should do afterwards.
Each question is about this video and could not be asked about any other. One thing in each, at most 60 characters in Korean or Japanese and 15 words elsewhere, answerable in one sentence. Nothing that `topic`, `answers` or `sources` already say. Nothing about length, style or filming.";

const OUTLINE: &str = "You plan a video before it is written. Give its `sections` in the order they are told, as many as `sections_wanted` says.
- The first section is the opening and the last one the ending, and their titles say so in the language of the video (Korean: 여는 말, 맺음). The other titles name what the section is about, in a few words.
- `points`: what is said there, each one a short note. Write the thing itself (\"7 minutes: only the middle is soft\"), not a direction to the writer (\"show the result\", \"ask the question\") and not a finished sentence of the script. One to three in the opening and the ending, two to four elsewhere, at most two in a video of 60 seconds or less.
- `leads_on`: a note on the question or the thing left open that makes the viewer stay for the next section. Empty in the last one.
- `share`: how much of the time the section takes, in percent. An opening is short: about 5 to 10 in a long video, 15 to 25 in a short one.
Let `template` decide what comes in which order, but name the sections after this video, never after the template. Open with the strongest thing there is, without greeting. Every section adds something new. The ending answers what the opening asked and leaves the viewer one thing to do.
Use `answers` and `sources` wherever they fit; `extra` comes before the template. Build the video on what is known. Only where it cannot do without a result, a number or an experience that nobody gave, a point is `{gap}` naming what is missing: two of them at most in the whole video.";

const HOOKS_TASK: &str = "You write three different openings for the same video. Each one replaces the whole first section of `outline`, says what it has to say, and leads into the second section without telling its content.
- `question`: a question this viewer has asked themselves, in their words, with something in it they did not expect.
- `story`: in the middle of a moment, with something to see. Only a moment the input tells of. If there is none, a moment of the viewer's own day.
- `fact`: the most surprising thing the input says, said plainly.
The first sentence has to work alone. No greeting, no name of the channel, no \"in this video\". About `goal` {unit} each, and never more than half as much again.";

const WORDS: &str = "Someone looks for facts for a video in an encyclopedia. Give three different titles of articles that are likely to exist there and to explain what the video is about: the thing itself, what happens in it, and something behind it. Each one a plain noun of one to three words, no sentence, not the title of the video.";

const SIFT: &str = "Someone uses `text` as a source for a video. Pick out the facts they can use: what happened, how it works, numbers with what they measure, names, dates, conditions and exceptions. Each fact is one short sentence that can be understood alone, with numbers and names exactly as in the text. Most useful first, 5 to 30 of them. Leave out opinions without a reason, advertising, and what the text says about itself.";

pub fn questions(app: &App, brief: &Brief) -> Out<Vec<String>> {
    let schema = object(&json!({ "questions": list(&text(300), 4, 4) }));
    let answer = ask(app, &system(QUESTIONS, &brief.language), &brief.input(12_000, json!({ "questions": null })), &schema, DRAFT)?;
    let mut out: Vec<String> = Vec::new();
    for q in answer["questions"].as_array().into_iter().flatten().map(|q| line(q, 300)) {
        if !q.is_empty() && !out.contains(&q) {
            out.push(q);
        }
    }
    out.truncate(4);
    if out.len() == 4 { Ok(out) } else { Err(no_ai()) }
}

/// The fewest and the most sections for a length.
fn wanted(seconds: i64) -> (usize, usize) {
    if seconds <= 60 {
        return (3, 4);
    }
    let minutes = seconds / 60;
    let mid = if minutes <= 16 { 4 + minutes / 4 } else { 8 + (minutes - 16) / 8 }.min(17) as usize;
    (mid - 1, mid + 1)
}

pub fn outline(app: &App, brief: &Brief) -> Out<(String, Vec<i64>)> {
    let (min, max) = wanted(brief.seconds);
    let one = object(&json!({ "title": text(100), "points": list(&text(POINT_MAX), 1, 6), "leads_on": text(POINT_MAX), "share": { "type": "integer", "minimum": 1, "maximum": 100 } }));
    let schema = object(&json!({ "sections": list(&one, min, max) }));
    let more = json!({ "template": brief.plan(), "sections_wanted": format!("{min} to {max}") });
    let answer = ask(app, &system(&OUTLINE.replace("{gap}", gap(&brief.language)), &brief.language), &brief.input(SOURCES_MAX, more), &schema, DRAFT)?;
    let mut rows: Vec<&Value> = answer["sections"].as_array().into_iter().flatten().collect();
    rows.retain(|r| !line(&r["title"], 100).is_empty());
    if rows.len() < 3 {
        return Err(no_ai());
    }
    if rows.len() > max {
        rows.drain(max - 1..rows.len() - 1);
    }
    let (mut parts, mut shares) = (Vec::new(), Vec::new());
    for (i, row) in rows.iter().enumerate() {
        let mut lines: Vec<String> = row["points"].as_array().into_iter().flatten().map(|p| line(p, POINT_MAX)).filter(|p| !p.is_empty()).map(|p| format!("- {p}")).collect();
        let on = line(&row["leads_on"], POINT_MAX);
        if !on.is_empty() && i + 1 < rows.len() {
            lines.push(format!("- → {on}"));
        }
        if lines.is_empty() {
            return Err(no_ai());
        }
        parts.push(format!("## {}\n{}", line(&row["title"], 100), lines.join("\n")));
        shares.push(row["share"].as_i64().unwrap_or(1).max(1));
    }
    Ok((parts.join("\n\n"), shares))
}

pub fn hooks(app: &App, brief: &Brief, outline: &str) -> Out<Vec<(&'static str, String)>> {
    let lang = &brief.language;
    let goal = count::target((brief.seconds / 12).clamp(4, 40), lang);
    let task = HOOKS_TASK.replace("{unit}", unit_name(lang));
    let schema = object(&HOOKS.iter().map(|w| (w.to_string(), text(2_000))).collect::<Map<_, _>>().into());
    let answer = ask(app, &spoken(&task, lang), &brief.input(20_000, json!({ "outline": outline, "goal": goal })), &schema, DRAFT)?;
    let first = count::sections(outline).first().map(|s| s.title.clone()).unwrap_or_default();
    let out: Vec<_> = HOOKS.into_iter().map(|w| (w, body(&answer[w], &first))).filter(|h| count::count(&h.1, lang) > 0).collect();
    if out.is_empty() { Err(no_ai()) } else { Ok(out) }
}

pub(super) fn unit_name(lang: &str) -> &'static str {
    if count::unit(lang) == "chars" { "characters without spaces and punctuation" } else { "words" }
}

pub fn search_words(app: &App, brief: &Brief) -> Out<Vec<String>> {
    let schema = object(&json!({ "words": list(&text(80), 3, 3) }));
    let input = json!({ "title": brief.title, "topic": brief.topic, "channel": brief.channel.about, "answers": brief.answers });
    let answer = ask(app, &system(WORDS, &brief.language), &filled(input), &schema, QUICK)?;
    let mut out: Vec<String> = Vec::new();
    for word in answer["words"].as_array().into_iter().flatten().map(|w| line(w, 80)) {
        if !word.is_empty() && !out.iter().any(|o| count::same_title(o, &word)) {
            out.push(word);
        }
    }
    out.truncate(3);
    if out.is_empty() { Err(no_ai()) } else { Ok(out) }
}

pub fn sift(app: &App, title: &str, whole: &str, language: &str) -> Out<String> {
    let sent = if whole.chars().count() <= SOURCES_MAX { whole.trim().to_string() } else { format!("{}\n…\n{}", clip(whole, SIFT_HEAD), tail(whole, SOURCES_MAX - SIFT_HEAD)) };
    let schema = object(&json!({ "facts": list(&text(400), 1, 30) }));
    let answer = ask(app, &system(SIFT, language), &json!({ "title": title, "text": sent }), &schema, DRAFT)?;
    let mut out = String::new();
    for fact in answer["facts"].as_array().into_iter().flatten().map(|f| line(f, 400)) {
        let fits = out.chars().count() + fact.chars().count() < FACTS_MAX;
        if !fact.is_empty() && fits && !out.contains(&fact) && count::doubts(&fact, whole).is_empty() {
            out.push_str(&format!("- {fact}\n"));
        }
    }
    if out.is_empty() { Err(no_ai()) } else { Ok(out.trim_end().to_string()) }
}
