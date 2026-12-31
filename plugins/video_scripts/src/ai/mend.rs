//! Changes to a text that is already there: a passage the person picked, and a talk about the whole.
use super::*;
use std::ops::Range;

const AROUND: usize = 4_000;
const PAST: usize = 10;
const TEXT_MAX: usize = 20_000;

const MEND: &str = "Someone picked a passage of their text and says what they want changed. Rewrite `picked` as `wish` asks, and nothing else.
What you give goes exactly where `picked` was, between `before` and `after`: it has to read on from the one and into the other. A passage that is part of a sentence stays part of a sentence. Do not say again what `before` or `after` say.
Keep the kind of text: headings (`## `), lists, bold and lines in brackets stay what they are, and nothing of that is added unless the wish asks for it. Keep the facts. Change as little as the wish needs, and keep the voice of the rest.";

const TALK: &str = "You help a person with the text of their video, `side` of which is open: the `outline` (sections `## title` with points `- …`) or the `script` that is read aloud. Answer what they just said, `said`. `past` is the talk so far, `picked` a passage they marked for this.

`reply`: at most three short sentences, like a colleague who has read the text. Talk about this text and name the place. No praise, no apology, no list of what you could do. If you were asked to check facts, name each statement that `sources` and `answers` do not bear out, or that differs from them; more sentences are fine then.

`change`: what to put in place of what, when the person wants the text changed. The person sees it beside the old text and decides, so the reply says what is different and why, not that it is done.
- `kind`: `none` when there is nothing to change or the person only asked something. `picked` replaces the marked passage. `sentence` replaces a short passage: `old` is that passage copied from the text letter by letter, long enough to occur only once. `sections` replaces whole sections, from number `from` to number `to`.
- `new`: the new text and nothing else. For `sections` it is all of these sections again, each with its `## title` line and with everything in them that stays. When the person wants a new section, this is the kind: `from` and `to` are the section before the new one, and `new` is that section word for word, followed by the new one with a `## ` line of its own.
- Choose the smallest one that does what was asked. One place only: when more places need it, do the most important one and say in the reply which is next. Replace all sections only when the person asks for the whole text.
- `old` is empty and `from` and `to` are 0 when they are not used. A section with `cut` is not shown in full: never replace it as a whole.
Changing the text keeps its facts, its voice, bold text and lines in brackets.";

fn context(whole: &str, picked: &str) -> (String, String) {
    match whole.find(picked) {
        Some(at) if !picked.is_empty() => {
            let (before, after) = (&whole[..at], &whole[at + picked.len()..]);
            let skip = before.chars().count().saturating_sub(AROUND);
            (before.chars().skip(skip).collect(), after.chars().take(AROUND).collect())
        }
        _ => (clip(whole, AROUND * 2), String::new()),
    }
}

/// The answer in the shape of what it replaces: the space around it, and no quotation marks or heading it did not have.
fn in_place(picked: &str, answer: &str) -> Option<String> {
    let bare = picked.trim();
    let mut new = answer.trim();
    if unquoted(bare) == bare {
        new = unquoted(new);
    }
    if !bare.lines().next().is_some_and(|l| count::heading(l).is_some()) {
        while let Some(first) = new.lines().next().filter(|l| count::heading(l).is_some()) {
            new = new[first.len()..].trim_start();
        }
    }
    let lead = &picked[..picked.len() - picked.trim_start().len()];
    let trail = &picked[picked.trim_end().len()..];
    (!new.is_empty()).then(|| format!("{lead}{new}{trail}"))
}

pub fn mend(app: &App, brief: &Brief, whole: &str, picked: &str, wish: &str) -> Out<String> {
    let (before, after) = context(whole, picked);
    let input = brief.input(12_000, json!({ "before": before, "picked": picked.trim(), "after": after, "wish": wish.trim() }));
    let schema = object(&json!({ "text": text(TEXT_MAX) }));
    let answer = ask(app, &spoken_change(MEND, &brief.language), &input, &schema, QUICK)?;
    in_place(picked, answer["text"].as_str().unwrap_or_default()).ok_or_else(no_ai)
}

/// The rules for spoken text without the one against headings: here they may be part of the text.
fn spoken_change(task: &str, lang: &str) -> String {
    let headings = SPOKEN.lines().last().unwrap_or_default();
    spoken(task, lang).replace(headings, "")
}

/// Where each section of `count::sections` stands in the text.
fn places(text: &str) -> Vec<Range<usize>> {
    let mut starts = vec![0];
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if count::heading(l).is_some() && at > 0 {
            starts.push(at);
        }
        at += l.len();
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().copied().zip(ends).map(|(a, b)| a..b).filter(|r| !text[r.clone()].trim().is_empty()).collect()
}

/// Makes a change that can be found again: `old` occurs in the text exactly once.
fn change(text: &str, picked: &str, cut: &[bool], asked: &Value) -> Option<(String, String)> {
    let places = places(text);
    let new = asked["new"].as_str().unwrap_or_default().trim();
    let trimmed = |r: Range<usize>| text[r].trim_end().to_string();
    let (old, new) = match asked["kind"].as_str()? {
        "sections" => {
            let (from, to) = (asked["from"].as_u64()? as usize, asked["to"].as_u64()? as usize);
            if from == 0 || to < from || to > places.len() || cut[from - 1..to].contains(&true) {
                return None;
            }
            let old = trimmed(places[from - 1].start..places[to - 1].end);
            let head = old.lines().next().filter(|l| count::heading(l).is_some() && count::heading(new).is_none());
            let new = head.filter(|_| !new.is_empty()).map_or_else(|| new.to_string(), |head| format!("{head}\n{new}"));
            (old, new)
        }
        "picked" if !picked.trim().is_empty() => (picked.trim().to_string(), in_place(picked.trim(), new)?),
        "sentence" => {
            let old = asked["old"].as_str().unwrap_or_default().trim().to_string();
            let new = in_place(&old, new)?;
            (old, new)
        }
        _ => return None,
    };
    if old.is_empty() || new.trim().is_empty() || old == new {
        return None;
    }
    match text.matches(old.as_str()).count() {
        1 => Some((old, new)),
        _ => None,
    }
}

/// `past` is who (`me` or `ai`) and what was said, the oldest first.
pub fn talk(app: &App, brief: &Brief, side: &str, whole: &str, past: &[(String, String)], said: &str, picked: &str) -> Out<(String, Option<(String, String)>)> {
    let parts: Vec<&str> = places(whole).into_iter().map(|r| whole[r].trim()).collect();
    let sent = share(parts.iter().copied(), SOURCES_MAX);
    let cut: Vec<bool> = parts.iter().zip(&sent).map(|(p, s)| s.len() < p.len()).collect();
    let shown: Vec<Value> = sent.iter().zip(&cut).enumerate().map(|(i, (t, c))| if *c { json!({ "n": i + 1, "text": t, "cut": true }) } else { json!({ "n": i + 1, "text": t }) }).collect();
    let recent: Vec<Value> = past.iter().skip(past.len().saturating_sub(PAST)).map(|(who, t)| json!({ "who": if who == "me" { "person" } else { "you" }, "text": clip(t, 4_000) })).collect();
    let more = json!({ "side": side, "text": shown, "past": recent, "said": said.trim(), "picked": picked.trim(), "template": brief.plan() });
    let place = json!({ "type": "integer", "minimum": 0, "maximum": parts.len() });
    let asked = object(&json!({ "kind": { "type": "string", "enum": ["none", "picked", "sentence", "sections"] }, "old": text(2_000), "from": place, "to": place, "new": text(TEXT_MAX) }));
    let schema = object(&json!({ "reply": text(4_000), "change": asked }));
    let answer = ask(app, &spoken_change(TALK, &brief.language), &brief.input(30_000, more), &schema, QUICK)?;
    let reply = clip(answer["reply"].as_str().unwrap_or_default(), 8_000);
    if reply.is_empty() {
        return Err(no_ai());
    }
    Ok((reply, change(whole, picked, &cut, &answer["change"])))
}
