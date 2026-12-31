//! The script itself, one section at a time.
use super::plan::unit_name;
use super::*;

const TEXT_MAX: usize = 40_000;

const WRITE: &str = "You write one section of the script of a video, `section`, from the plan in `outline`. The person will read it aloud word for word.
- Say what the `points` of this section are about, in the order that sounds best. A point is a note: put it into words of your own. A point that begins with → is where the section has to leave the viewer: end on it, as part of the talk and not as an announcement.
- `place` says whether this is the opening, the middle or the ending. The opening begins with its strongest sentence and does not greet, unless `voice` does. The ending answers what the opening asked, asks for one thing at most, and stops.
- `before` is the end of what was already said. Go on from there without repeating its words, its examples or its way of beginning. Other sections of `outline` are written elsewhere: do not tell their content here.
- Length: `goal` {unit} of spoken text. That is {talk}. Lines in brackets do not count. Writers fall short here: go through the points one by one and give each its share of the sentences. Make it longer by slowing down where it matters: what one sees, hears and smells at that moment, why it happens, what usually goes wrong, what it means for the viewer. Never by saying things twice.";

const HOLD: &str = "You edit one section of a video script so that people keep watching. Find where a viewer would leave and change that place only:
- Something is explained before anybody wants to know it: let the question come first.
- The answer is given away in the first sentence, and the rest only fills up: hold it back a few sentences.
- Three or more sentences go by with nothing new to see or think: cut or make it concrete.
- The end of the section closes everything: leave one thing open that `after`, the beginning of the next section, takes up. If `after` is empty this is the ending, and it closes.
If none of this is the case, give the section back as it is. Work only with what stands in the section: no new fact, event, example or line in brackets. Keep every fact and number, every line in brackets and bold text, and about the length. No tricks: never promise something the script does not give, never announce (\"stay until the end\", \"more on that later\").";

const POLISH: &str = "You make one section of a video script sound like the person who will say it.
- Go by `voice` and `samples_of_the_voice`: the words, the length of the sentences, how it moves on. What `voice` says to avoid does not appear.
- Change written language into spoken language, inflated words into plain ones, a general word into the exact one. Join sentences that were chopped for effect.
- `before` is what was said before this section. What was already said there, or twice in here, is said once: cut the second time. A turn of phrase used there is not used again.
Work only with what stands in the section: no new fact, event, example or line in brackets. Keep every fact and number, every line in brackets and bold text, and about the length. A sentence that is already good stays as it is.";

const FIT: &str = "You bring one section of a video script to a given length: `goal` {unit} of spoken text, which is {talk}. It has {now} now.
- Too long: cut whole sentences, the least needed first. What is left still has to follow.
- Too short: open up what is already there with more to see, one step more in between, or a fact from `sources` or `answers` that belongs here. Never with filler or by saying things twice.
Keep the voice, the facts, the beginning, the end and the lines in brackets.";

fn talk_time(goal: i64, lang: &str) -> String {
    let sentence = if count::unit(lang) == "chars" { 17 } else { 11 };
    format!("{} seconds of talking, or about {} sentences", goal * 60 / count::per_minute(lang).max(1), (goal / sentence).max(1))
}

fn answer(app: &App, brief: &Brief, task: &str, input: &Value, title: &str) -> Out<String> {
    let schema = object(&json!({ "text": text(TEXT_MAX) }));
    let answer = ask(app, &spoken(task, &brief.language), input, &schema, SECTION)?;
    Ok(body(&answer["text"], title))
}

/// `n` counts from 0 and is the place in `count::sections(outline)`. `goal` is in the unit of the language.
pub fn section(app: &App, brief: &Brief, outline: &str, n: usize, goal: i64, before: &str) -> Out<String> {
    let all = count::sections(outline);
    let it = all.get(n).ok_or_else(|| user("error.no_outline"))?;
    let place = if n == 0 { "opening" } else if n + 1 == all.len() { "ending" } else { "middle" };
    let task = WRITE.replace("{unit}", unit_name(&brief.language)).replace("{talk}", &talk_time(goal, &brief.language));
    let more = json!({ "outline": outline, "section": { "title": it.title, "points": it.body, "place": place }, "goal": goal, "before": tail(before, 3_000) });
    let text = answer(app, brief, &task, &brief.input(SOURCES_MAX, more), &it.title)?;
    if text.is_empty() { Err(no_ai()) } else { Ok(text) }
}

/// An edit that lost most of the section or swelled it is not an edit.
fn kept(old: &str, new: String, lang: &str) -> String {
    let (was, is) = (count::count(old, lang), count::count(&new, lang));
    if is == 0 || is * 100 < was * 60 || is * 100 > was * 160 { old.to_string() } else { new }
}

pub fn hold(app: &App, brief: &Brief, title: &str, text: &str, after: &str) -> Out<String> {
    let input = brief.input(0, json!({ "section": { "title": title, "text": text }, "after": clip(after, 1_000) }));
    Ok(kept(text, answer(app, brief, HOLD, &input, title)?, &brief.language))
}

pub fn polish(app: &App, brief: &Brief, title: &str, text: &str, before: &str) -> Out<String> {
    let input = brief.input(0, json!({ "section": { "title": title, "text": text }, "before": tail(before, 6_000) }));
    Ok(kept(text, answer(app, brief, POLISH, &input, title)?, &brief.language))
}

/// Gives the section back as it was when the answer is no closer to the goal.
pub fn fit(app: &App, brief: &Brief, title: &str, text: &str, goal: i64) -> Out<String> {
    let lang = &brief.language;
    let now = count::count(text, lang);
    let task = FIT.replace("{unit}", unit_name(lang)).replace("{talk}", &talk_time(goal, lang)).replace("{now}", &now.to_string());
    let input = brief.input(SOURCES_MAX, json!({ "section": { "title": title, "text": text }, "goal": goal }));
    let new = answer(app, brief, &task, &input, title)?;
    let is = count::count(&new, lang);
    Ok(if is > 0 && (is - goal).abs() < (now - goal).abs() { new } else { text.to_string() })
}
