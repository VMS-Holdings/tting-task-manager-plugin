//! First drafts of what a channel keeps: its voice, who watches, the rules of its titles and templates.
use super::*;

const TRAITS: [(&str, &str); 20] = [
    ("about", "who is talking and how it feels to listen to them, in one or two sentences"),
    ("age", "the age the voice sounds like"),
    ("job", "the occupation the voice sounds like"),
    ("temper", "character, in two or three words"),
    ("expert", "how much of an expert they present themselves as"),
    ("rhythm", "how long the sentences are and how they alternate"),
    ("energy", "how loud or calm, and where it rises"),
    ("stress", "how something important is marked"),
    ("opening", "how a video begins"),
    ("bridges", "how they get from one point to the next"),
    ("call", "how and how often they ask for a comment or a subscription"),
    ("figures", "what they compare things with and what they give as a reason"),
    ("humor", "what kind of humor, and how much"),
    ("level", "`simple` for easy words, `talk` for everyday conversation, `refined` for demanding words"),
    ("sentences", "the shape of the sentences and their endings"),
    ("avoid", "words they do not use, separated by commas"),
    ("phrases", "expressions they use again and again, separated by commas"),
    ("dos", "what to always do, one or two things"),
    ("donts", "what to never do, one or two things"),
    ("example", "three to five sentences that sound exactly like this voice, about something this channel would talk about"),
];

const AUDIENCE: [(&str, &str); 5] = [
    ("basics", "age, living situation, work, as far as it matters for the channel"),
    ("mind", "what they want and what worries or annoys them about the subject"),
    ("online", "what they look for and watch, and how"),
    ("life", "when and where in their day this channel comes up"),
    ("questions", "two or three questions they keep asking, in their own words"),
];

const VOICE: &str = "You describe how a person talks, so that scripts can be written in their voice. `say` is how they put it themselves, `writings` are texts of theirs, and `channel` is what they make.
Take from `writings` what is really there: the endings, the length of the sentences, words that return, how a point begins. Describe the way of talking, not the content. Every entry is a short instruction somebody else could follow. Leave an entry empty (\"\") when neither `say` nor `writings` gives a reason for it: a guess is worse than nothing. `phrases` holds only expressions that stand in `writings` or `say`. `about`, `rhythm`, `opening` and `example` are always filled. `example` is new text, not copied, and claims no result or number.
The entries:";

const REVOICE: &str = "You change the description of how a person talks. `now` is the description, `say` what they want different, `writings` texts of theirs.
Give only the entries that have to change for that, in full. An entry that should go away is given empty (\"\"). If `say` changes how it sounds, `example` changes along. Leave out every entry that stays.
The entries:";

const SAMPLE: &str = "Write one paragraph of a video script, 4 to 6 sentences, so that a person can hear whether a voice is right. Take an everyday subject this channel would talk about and say one small useful thing about it. The voice is the point: its rhythm, its words, its way of beginning have to be heard. No line in brackets.";

const VIEWER: &str = "You describe the person who watches a video channel, so that its videos can be made for them. Go by `channel`; `filled_in` is what the owner has already written and is right. Describe one typical viewer and not everybody. Each entry one or two short sentences, concrete enough to choose a topic by. It is a first draft the owner corrects: no percentages, no research, nothing that sounds measured.
The entries:";

const RULES: &str = "`titles` are the titles of a video channel. Say how they are built, as rules for writing the next one: how long they are, what comes first, whether they use numbers, questions, brackets or names, how much they give away, which words return, how they end. Only what holds for most of them. 3 to 6 rules, each one short sentence that tells what to do, without quoting a whole title.";

const TEMPLATE: &str = "`texts` are scripts or transcripts of videos. Work out how they are told, as a plan somebody can use for a video on any other subject. When there are several, take what they have in common.
- `name`: two or three words for this way of telling.
- `about`: when to use it, in one short phrase.
- `parts`: 4 to 9 parts in order. `part` names what the part is there for, in one to three words. `how` says in one or two sentences what is done there: how it begins, how much time it takes compared with the rest, how it hands over to the next part.
Take over nothing of the content: no sentences, names, numbers or subjects of the texts.";

fn entries(of: &[(&str, &str)]) -> String {
    of.iter().map(|(k, what)| format!("\n- `{k}`: {what}")).collect()
}

fn trait_schema(all: bool) -> Value {
    let fields = TRAITS.iter().map(|(k, _)| (k.to_string(), if *k == "level" { json!({ "type": "string", "enum": ["simple", "talk", "refined", ""] }) } else { text(if *k == "example" { 1_500 } else { 400 }) }));
    let mut schema = object(&fields.collect::<Map<_, _>>().into());
    if !all {
        schema["required"] = json!([]);
    }
    schema
}

/// All entries of a voice. With `now`, those the model did not name stay as they are.
pub fn voice(app: &App, channel: &Channel, say: &str, writings: &[String], now: &[(String, String)]) -> Out<Vec<(String, String)>> {
    let first = now.iter().all(|(_, v)| v.trim().is_empty());
    let task = format!("{}{}", if first { VOICE } else { REVOICE }, entries(&TRAITS));
    let input = json!({ "channel": channel.told(), "say": say.trim(), "writings": share(writings.iter().map(String::as_str), SOURCES_MAX), "now": pairs(now) });
    let answer = ask(app, &system(&task, &channel.language), &filled(input), &trait_schema(first), DRAFT)?;
    let mut changed = false;
    let out: Vec<(String, String)> = TRAITS.iter().map(|(key, _)| {
        let old = now.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
        let new = answer[*key].as_str().map(|v| clip(v, if *key == "example" { 2_000 } else { 500 }));
        let new = new.filter(|v| *key != "level" || ["simple", "talk", "refined", ""].contains(&v.as_str())).unwrap_or_else(|| old.clone());
        changed |= new != old;
        (key.to_string(), new)
    }).collect();
    if changed { Ok(out) } else { Err(no_ai()) }
}

/// One paragraph in the voice of the channel.
pub fn sample_of(app: &App, channel: &Channel) -> Out<String> {
    let schema = object(&json!({ "text": text(1_500) }));
    let answer = ask(app, &spoken(SAMPLE, &channel.language), &channel.input(json!({ "title_rules": null })), &schema, DRAFT)?;
    let text = body(&answer["text"], "").lines().filter(|l| !is_cue(l)).collect::<Vec<_>>().join("\n");
    let text = body(&json!(text), "");
    if text.is_empty() { Err(no_ai()) } else { Ok(text) }
}

/// All five entries. Those the person has written stay as they are.
pub fn audience(app: &App, channel: &Channel, now: &[(String, String)]) -> Out<Vec<(String, String)>> {
    let has = |key: &str| now.iter().find(|(k, v)| k == key && !v.trim().is_empty()).map(|(_, v)| v.clone());
    let schema = object(&AUDIENCE.iter().map(|(k, _)| (k.to_string(), text(500))).collect::<Map<_, _>>().into());
    let task = format!("{VIEWER}{}", entries(&AUDIENCE));
    let input = json!({ "channel": { "about": channel.about.trim() }, "filled_in": pairs(now) });
    let answer = ask(app, &system(&task, &channel.language), &filled(input), &schema, DRAFT)?;
    let out: Vec<(String, String)> = AUDIENCE.iter().map(|(k, _)| (k.to_string(), has(k).unwrap_or_else(|| clip(answer[*k].as_str().unwrap_or_default(), 1_000)))).collect();
    if out.iter().all(|(k, v)| v.is_empty() || has(k).is_some()) { Err(no_ai()) } else { Ok(out) }
}

pub fn title_rules(app: &App, channel: &Channel, titles: &[String]) -> Out<String> {
    let schema = object(&json!({ "rules": list(&text(200), 1, 6) }));
    let titles: Vec<String> = titles.iter().take(50).map(|t| clip(t, TITLE_MAX)).collect();
    let answer = ask(app, &system(RULES, &channel.language), &json!({ "channel": channel.told(), "titles": titles }), &schema, DRAFT)?;
    let rules: Vec<String> = answer["rules"].as_array().into_iter().flatten().map(|r| line(r, 200)).filter(|r| !r.is_empty()).take(6).collect();
    let mut out = String::new();
    for rule in rules {
        if out.chars().count() + rule.chars().count() < 1_000 {
            out.push_str(&rule);
            out.push('\n');
        }
    }
    if out.is_empty() { Err(no_ai()) } else { Ok(out.trim_end().to_string()) }
}

/// Name, when to use it, and the plan.
pub fn template(app: &App, texts: &[String], language: &str) -> Out<(String, String, String)> {
    let part = object(&json!({ "part": text(60), "how": text(500) }));
    let schema = object(&json!({ "name": text(60), "about": text(200), "parts": list(&part, 3, 9) }));
    let input = json!({ "texts": share(texts.iter().take(5).map(String::as_str), SOURCES_MAX) });
    let answer = ask(app, &system(TEMPLATE, language), &input, &schema, DRAFT)?;
    let parts = answer["parts"].as_array().into_iter().flatten().take(9).map(|p| (line(&p["part"], 60), line(&p["how"], 500)));
    let body = parts.filter(|(p, how)| !p.is_empty() && !how.is_empty()).map(|(p, how)| format!("- {p}: {how}")).collect::<Vec<_>>().join("\n");
    let name = line(&answer["name"], 60);
    if name.is_empty() || body.chars().count() < 100 { Err(no_ai()) } else { Ok((name, line(&answer["about"], 200), body)) }
}
