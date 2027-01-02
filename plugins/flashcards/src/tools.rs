//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::store::{self, Card, Filter};
use crate::study::{self, Said};
use crate::{make, sample, stats};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const PROPOSALS: &str = "edit_flashcard_proposals";
const DECK: &str = "edit_flashcard_deck";
const CARD: &str = "edit_flashcard";
const STUDY: &str = "flashcards_study";
const SAMPLES: &str = "flashcards_samples";
const MOST: usize = 100;
/// Fronts named on a card.
const NAMED: usize = 10;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, covers, asks: false }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

struct Tool {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

const TOOLS: [Tool; 5] = [
    Tool {
        name: PROPOSALS,
        does: "Corrects the proposed cards and puts them in a deck. Nothing is in a deck before `save`.",
        acts: &[
            act("save", "Puts proposals in a deck: the one with `deck_id`, or the one named `deck_name`, which is made when it is not there. Without `ids`, the chosen ones; the others are then dropped. With `ids`, only those; the others stay. Cards the deck has already are skipped unless `allow_duplicates`.", &[], &["deck_id", "deck_name", "ids", "allow_duplicates"], &["make.save"]),
            act("update", "Corrects proposals or changes whether they are chosen.", &["cards"], &[], &["make.update"]),
            act("choose_all", "Chooses all proposals the deck does not have yet, or none.", &["chosen"], &[], &["make.choose"]),
            act("set_deck", "Sets the deck they are meant for, without saving: the one with `deck_id`, or a new one named `deck_name`. Marks the cards that deck has already.", &[], &["deck_id", "deck_name"], &["make.target"]),
            asks(act("discard", "Drops all proposals, for good.", &[], &[], &["make.discard"])),
        ],
    },
    Tool {
        name: DECK,
        does: "Changes decks.",
        acts: &[
            act("create", "Makes an empty deck.", &["name"], &["kind"], &["decks.add"]),
            act("update", "Changes the name or the kind of a deck.", &["deck_id"], &["name", "kind"], &["decks.update"]),
            asks(act("delete", "Removes a deck with its cards and answers, for good.", &["deck_id"], &[], &["decks.delete"])),
        ],
    },
    Tool {
        name: CARD,
        does: "Changes cards in decks.",
        acts: &[
            act("add", "Adds 1 to 100 cards to a deck. Cards the deck has already are skipped unless `allow_duplicates`.", &["deck_id", "cards"], &["allow_duplicates"], &["cards.add"]),
            act("update", "Corrects cards. What is not given stays, and so do the box and the next day.", &["cards"], &[], &["cards.update"]),
            act("move", "Moves cards to another deck with their boxes and answers.", &["ids", "deck_id"], &["allow_duplicates"], &["cards.move"]),
            asks(act("delete", "Removes 1 to 100 cards and their answers, for good.", &["ids"], &[], &["cards.delete"])),
        ],
    },
    Tool {
        name: STUDY,
        does: "Asks the user one card at a time. Never tell the answer before the user has answered.",
        acts: &[
            act("start", "Starts the cards due today, or practice, and gives the first question. A round that is open goes on instead, unless `restart`.", &[], &["source", "deck_id", "direction", "restart"], &["study.start"]),
            act("next", "Gives the question that is asked now, or opens the next round when this one is finished.", &[], &[], &["study.next", "study.state"]),
            act("answer", "Judges the user's own words for the card that is asked now. An empty `said` means the user does not know. Gives the verdict, the right answer, the reason and when the card comes back.", &["card_id", "said"], &[], &["study.answer", "study.grade"]),
            act("set_verdict", "Sets or changes right or wrong for an answer, when the user says so.", &["answer_id", "verdict"], &[], &["study.verdict"]),
            act("result", "The answers of this round and the score.", &[], &[], &["study.state"]),
            act("end", "Closes the open round. The answers given stay.", &[], &[], &["study.end"]),
            act("set_options", "Sets what the screen starts a round with. In a conversation the user always writes.", &["direction", "method"], &[], &["study.options"]),
        ],
    },
    Tool {
        name: SAMPLES,
        does: "Made-up decks to look around with.",
        acts: &[
            act("add", "Adds two made-up decks with a history, and gives a text to make cards from.", &[], &[], &["sample.load"]),
            asks(act("remove", "Removes everything made up. The user's own stays.", &[], &[], &["sample.clear"])),
        ],
    },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn prop(tool: &str, k: &str) -> Value {
    let text = json!({ "type": "string" });
    match k {
        "deck_id" => json!({ "type": "integer", "description": "From flashcards_decks." }),
        "deck_name" | "name" => json!({ "type": "string", "maxLength": 60 }),
        "ids" if tool == PROPOSALS => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "description": "Of proposals, from flashcards_proposals." }),
        "ids" => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of cards, from flashcards_cards." }),
        "allow_duplicates" | "restart" | "chosen" => json!({ "type": "boolean" }),
        "kind" => json!({ "type": "string", "enum": ["word", "term"], "description": "`word`: words and their meaning. `term`: terms and their explanation." }),
        "source" => json!({ "type": "string", "enum": ["due", "deck", "wrong", "often"], "description": "`due` (default): cards due today. Practice, on any day: `deck` (a whole deck, needs `deck_id`), `wrong` (missed in the last round), `often` (often missed)." }),
        "direction" => json!({ "type": "string", "enum": ["forward", "reverse"], "description": "`forward` (default): see the front, say the back. `reverse`: see the back, write the front, letter by letter." }),
        "method" => json!({ "type": "string", "enum": ["write", "flip"], "description": "`write`: write the answer. `flip`: turn the card over and judge oneself." }),
        "card_id" => json!({ "type": "integer", "description": "`card_id` of the question." }),
        "answer_id" => json!({ "type": "integer", "description": "`answer_id` of the judged answer." }),
        "verdict" => json!({ "type": "string", "enum": ["right", "wrong"] }),
        "cards" => {
            let mut props = json!({ "front": { "type": "string", "maxLength": 200 }, "back": { "type": "string", "maxLength": 500 }, "example": { "type": "string", "maxLength": 300 }, "id": { "type": "integer", "description": "Needed to update, left out to add." } });
            if tool == PROPOSALS {
                props["chosen"] = json!({ "type": "boolean" });
            }
            json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": { "type": "object", "properties": props, "additionalProperties": false } })
        }
        _ => text,
    }
}

/// Outside the app there is no model to read a text, so only `split` is left there.
fn make_tool(outside: bool) -> Value {
    let (reads, needs) = if outside {
        ("Makes card proposals from lines with two sides (tab, \" - \" or \":\"), as they are, without AI. Needs `split`: AI reads a text only inside the app.", "Needed unless `stop`.")
    } else {
        ("Makes card proposals from a text and returns at once. Look at flashcards_proposals until `state` is no longer `reading`. With `split`, lines with two sides (tab, \" - \" or \":\") become cards as they are, without AI.", "The text as the user gave it. Needed unless `stop`.")
    };
    let mut props = json!({
        "text": { "type": "string", "maxLength": make::TEXT_MAX, "description": needs },
        "kind": prop("", "kind"),
        "split": { "type": "boolean" }, "stop": { "type": "boolean", "description": "Stops the making. What is made so far stays." }
    });
    if !outside {
        props["level"] = json!({ "type": "string", "enum": ["auto", "easy", "hard"], "description": "For running text: `easy` also takes easy words, `hard` only difficult ones." });
    }
    json!({ "name": "flashcards_make", "annotations": { "readOnlyHint": false }, "inputSchema": schema(props, &[]), "covers": ["make.start", "make.split", "make.stop"],
        "description": format!("{reads} When proposals wait already, nothing is made.") })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let read = |name: &str, does: &str, covers: &[&str], props: Value| json!({ "name": name, "covers": covers, "description": does, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, &[]) });
    let deck = json!({ "type": "integer", "description": "Only this deck. From flashcards_decks." });
    let mut out = vec![
        read("flashcards_today", "How many cards are due today, in all and by deck, how many come in the next 7 days, and how far the open round is and what the screen starts one with.", &["state"], json!({})),
        read("flashcards_decks", "All decks with their ids, how many cards they have, how many are due and how much is learned.", &["state"], json!({})),
        read(
            "flashcards_cards",
            "Finds cards and their ids. Shows both sides, so do not use it to choose quiz questions. `total` counts all that match.",
            &["deck", "cards.get"],
            json!({ "deck_id": deck, "find": { "type": "string", "description": "Letters in the front, the back or the example." }, "due_only": { "type": "boolean" }, "often_wrong": { "type": "boolean", "description": "Only cards missed twice or more in 30 days." }, "limit": { "type": "integer", "minimum": 1, "maximum": MOST, "default": 20 } }),
        ),
        read("flashcards_stats", "The last 7 days, cards by box, the days ahead and the cards often missed.", &["stats"], json!({ "deck_id": deck })),
        read("flashcards_proposals", "Cards made from a text that are in no deck yet, and how far the making is, with the text in the box on the screen.", &["make.state"], json!({})),
        make_tool(outside),
    ];
    for t in &TOOLS {
        let acts: Vec<&Act> = t.acts.iter().filter(|a| !outside || !a.asks).collect();
        let line = |a: &&Act| {
            let join = |keys: &[&str]| keys.join("`, `");
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", join(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May have `{}`.", join(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), prop(t.name, k));
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": t.name, "description": format!("{}\n{}", t.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "covers": acts.iter().flat_map(|a| a.covers).collect::<BTreeSet<_>>(), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        out.push(tool);
    }
    out
}

/// The methods a person must allow each time the assistant presses for them on the screen.
pub fn asking() -> Vec<&'static str> {
    TOOLS.iter().flat_map(|t| t.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect()
}

/// The methods no tool does, and why.
pub fn left_out() -> Value {
    json!({
        "rev": "A number the screen and the widget compare every few seconds to see whether something changed.",
        "make.draft": "Keeps what is being typed in the box. `flashcards_proposals` reads it, and `flashcards_make` takes its text itself.",
    })
}

/// Which tools read and change each table.
pub fn data() -> Value {
    json!({
        "decks": { "reads": ["flashcards_decks"], "changes": [DECK, PROPOSALS, SAMPLES] },
        "cards": { "reads": ["flashcards_cards"], "changes": [CARD, DECK, PROPOSALS, STUDY, SAMPLES] },
        "answers": { "reads": ["flashcards_stats"], "changes": [STUDY, CARD, DECK, SAMPLES] },
        "proposals": { "reads": ["flashcards_proposals"], "changes": ["flashcards_make", PROPOSALS, SAMPLES] },
        "settings": { "reads": ["flashcards_today", "flashcards_proposals"], "changes": [STUDY, "flashcards_make", PROPOSALS, SAMPLES],
            "why": "The open round, what a round starts with, and the text and the deck new cards are made from. The rest are the plugin's own: the language, a copy of the app's settings and the number of the last change." },
    })
}

fn act_of(name: &str, args: &Value) -> Out<&'static Act> {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let action = args["action"].as_str().unwrap_or_default();
    let names = || tool.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", ");
    let act = tool.acts.iter().find(|a| a.name == action).ok_or_else(|| tell(format!("`action` must be one of: {}", names())))?;
    match act.needs.iter().find(|k| args[**k].is_null()) {
        Some(k) => Err(tell(format!("`{action}` needs `{k}`"))),
        None => Ok(act),
    }
}

/// The deck of `deck_id`, when there is one in the call.
fn deck_id(c: &Connection, args: &Value) -> Out<Option<i64>> {
    let Some(v) = args.get("deck_id").filter(|v| !v.is_null()) else { return Ok(None) };
    let id = v.as_i64().ok_or_else(|| tell("`deck_id` must be a number"))?;
    store::deck_name(c, id).map_err(|_| tell(format!("No deck {id}. Find decks with flashcards_decks.")))?;
    Ok(Some(id))
}

fn card(c: &Connection, id: i64) -> Out<Card> {
    store::card(c, id).map_err(|_| tell(format!("No card {id}. Find cards with flashcards_cards.")))
}

fn card_ids(c: &Connection, args: &Value) -> Out<Vec<i64>> {
    let ids = store::ids(&args["ids"]);
    if ids.is_empty() || ids.len() > MOST {
        return Err(tell(format!("`ids` must hold 1 to {MOST} ids")));
    }
    for id in &ids {
        card(c, *id)?;
    }
    Ok(ids)
}

fn rows(args: &Value) -> Out<&Vec<Value>> {
    args["cards"].as_array().filter(|a| (1..=MOST).contains(&a.len())).ok_or_else(|| tell(format!("`cards` must hold 1 to {MOST} cards")))
}

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What a call that needs approval would remove now, in the language the person reads.
fn plan(app: &App, c: &Connection, name: &str, args: &Value, lang: &str) -> Out<Plan> {
    let texts = app.env().texts;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, &format!("ask.{key}"), vars);
    let line = |key: &str, n: i64| (say(key, &[]), n.to_string());
    Ok(match name {
        DECK => {
            let id = deck_id(c, args)?.unwrap_or_default();
            let (cards, title) = (store::ids_of(c, id)?, store::deck_name(c, id)?.0);
            let answers = store::answers_of(c, &cards)?;
            let rows = vec![(say("name", &[]), title.clone()), line("cards", cards.len() as i64), line("answers", answers)];
            Plan { title: say("delete_deck", &[]), rows, stamp: stamp(&(id, title, cards)) }
        }
        CARD => {
            let ids = card_ids(c, args)?;
            let cards = ids.iter().map(|id| card(c, *id)).collect::<Out<Vec<_>>>()?;
            let mut fronts: Vec<String> = cards.iter().take(NAMED).map(|x| x.front.clone()).collect();
            if cards.len() > NAMED {
                fronts.push(say("more", &[("n", (cards.len() - NAMED).to_string())]));
            }
            let rows = vec![(say("which", &[]), fronts.join("\n")), line("cards", ids.len() as i64), line("answers", store::answers_of(c, &ids)?)];
            Plan { title: say("delete_cards", &[]), rows, stamp: stamp(&cards.iter().map(|x| (x.id, &x.front, &x.back)).collect::<Vec<_>>()) }
        }
        PROPOSALS => {
            let all = make::rows(c)?;
            if all.is_empty() {
                return Err(tell("There are no proposals to drop."));
            }
            let mut fronts: Vec<String> = all.iter().take(NAMED).map(|r| r.front.clone()).collect();
            if all.len() > NAMED {
                fronts.push(say("more", &[("n", (all.len() - NAMED).to_string())]));
            }
            let rows = vec![(say("which", &[]), fronts.join("\n")), line("cards", all.len() as i64)];
            Plan { title: texts.t(lang, "make.discard", &[]), rows, stamp: stamp(&all.iter().map(|r| (r.id, &r.front, &r.back, &r.example)).collect::<Vec<_>>()) }
        }
        _ => {
            if !sample::is_on(c)? {
                return Err(tell("There is nothing made up to remove."));
            }
            let (decks, cards) = sample::count(c)?;
            Plan { title: say("clear_sample", &[]), rows: vec![line("decks", decks), line("cards", cards)], stamp: stamp(&(decks, cards)) }
        }
    })
}

/// A question without its answer.
fn question(study: &Value) -> Value {
    let q = &study["question"];
    if q.is_null() {
        return Value::Null;
    }
    let task = if study["direction"] == "reverse" { "The user writes the front of this card." } else { "The user says what this means." };
    json!({ "card_id": q["card"], "deck": q["deck"], "kind": q["kind"], "ask": q["ask"], "task": task })
}

fn progress(study: &Value) -> Value {
    json!({ "answered": study["result"]["total"], "of": study["total"], "round_finished": study["done"], "left_after_round": study["left"], "practice": study["practice"] })
}

fn judged(a: &Value) -> Value {
    json!({ "answer_id": a["id"], "card_id": a["card"], "ask": a["ask"], "said": a["said"], "verdict": a["verdict"], "right_answer": a["want"], "example": a["example"],
        "why": a["why"], "hint": a["hint"], "box": a["box"], "practice": !a["review"].as_bool().unwrap_or(true) })
}

fn asked(study: &Value) -> Rpc {
    let q = question(study);
    let said = match q["ask"].as_str() {
        Some(ask) => format!("Question {} of {}: {ask}", study["at"], study["total"]),
        None => "This round is finished. Get the score with `result`.".into(),
    };
    done(said, json!({ "question": q, "progress": progress(study) }))
}

fn studying(app: &Arc<App>, action: &str, args: &Value) -> Rpc {
    let c = app.db()?;
    let open = study::session(&c)?;
    let need = || open.as_ref().ok_or_else(|| tell("No round is open. Use `start` first."));
    match action {
        "start" => {
            let deck = deck_id(&c, args)?;
            if args["restart"] != true && open.as_ref().is_some_and(|s| !s.done()) {
                return asked(&app.study(&c)?);
            }
            let source = args["source"].as_str().unwrap_or("due");
            if source == "deck" && deck.is_none() {
                return Err(tell("`deck` as a source needs `deck_id`"));
            }
            if source == "wrong" {
                need()?;
            }
            asked(&app.start(&json!({ "source": source, "deck": deck, "direction": args["direction"].as_str().unwrap_or("forward"), "method": "write" }))?)
        }
        "next" => {
            need()?;
            drop(c);
            asked(&app.call("study.next", &json!({}))?)
        }
        "answer" => {
            let s = need()?;
            let id = args["card_id"].as_i64().unwrap_or_default();
            if s.question() != Some(id) && !s.batch.iter().any(|(card, _)| *card == id) {
                return Err(tell(format!("Card {id} is not in this round. Get the question with `next`.")));
            }
            let said = args["said"].as_str().unwrap_or_default();
            let (answer, ask_ai) = app.answer(id, &if said.trim().is_empty() { Said::Dunno } else { Said::Words(said) })?;
            let a = if ask_ai { app.grade(answer)? } else { app.answer_json(&c, answer)? };
            let study = app.study(&c)?;
            let summary = match a["verdict"].as_str() {
                Some(v) => format!("{v}. The answer is: {}", a["want"].as_str().unwrap_or_default()),
                None => "AI could not judge it. Show the right answer, ask the user whether theirs was right, and keep it with `set_verdict`.".into(),
            };
            done(summary, json!({ "answer": judged(&a), "progress": progress(&study), "next": if study["done"] == true { "This round is finished: use `result`." } else { "Use `next` for the next question." } }))
        }
        "set_verdict" => {
            let id = args["answer_id"].as_i64().unwrap_or_default();
            let verdict = args["verdict"].as_str().filter(|v| ["right", "wrong"].contains(v)).ok_or_else(|| tell("`verdict` must be right or wrong"))?;
            study::get(&c, id).map_err(|_| tell(format!("No answer {id}. Find answers of this round with `result`.")))?;
            drop(c);
            let a = app.verdict(id, verdict)?;
            done(format!("Set to {verdict}."), judged(&a))
        }
        "end" => {
            need()?;
            app.write(|c| study::end(c).map(|_| Value::Null))?;
            done("Round closed.", json!({ "ended": true }))
        }
        "set_options" => {
            let pick = |k: &str, of: [&'static str; 2]| of.into_iter().find(|v| args[k] == *v).ok_or_else(|| tell(format!("`{k}` must be {} or {}", of[0], of[1])));
            let (direction, method) = (pick("direction", ["forward", "reverse"])?, pick("method", ["write", "flip"])?);
            app.write(|c| study::set_options(c, direction, method).map(|_| Value::Null))?;
            done("Set.", json!({ "direction": direction, "method": method }))
        }
        _ => {
            need()?;
            let study = app.study(&c)?;
            let r = &study["result"];
            let answers: Vec<Value> = r["answers"].as_array().into_iter().flatten().map(judged).collect();
            let result = json!({ "answered": r["total"], "judged": r["decided"], "right": r["right"], "percent": r["percent"], "not_judged": r["open"], "due_tomorrow": r["tomorrow"], "answers": answers, "progress": progress(&study) });
            done(format!("{} of {} judged answers right.", r["right"], r["decided"]), result)
        }
    }
}

fn proposals(app: &App, c: &Connection) -> Rpc {
    let m = make::json(c, app)?;
    let n = m["rows"].as_array().map_or(0, Vec::len);
    let said = match m["state"].as_str() {
        Some("reading") => format!("Still reading: {} of {} parts. {n} cards so far.", m["done"], m["total"]),
        Some("failed") => format!("AI did not answer. {n} cards were made before that."),
        _ => format!("{n} cards wait to be put in a deck."),
    };
    let result = json!({ "state": m["state"], "done": m["done"], "total": m["total"], "not_in_text": m["dropped"], "lines_not_split": m["skipped"], "only_first_300_lines": m["cut"],
        "suggested_name": m["target"]["name"], "deck_id": m["target"]["deck"], "proposals": m["rows"], "sample": make::job(c)?["sample"] == true });
    done(said, result)
}

fn making(app: &Arc<App>, args: &Value, outside: bool) -> Rpc {
    if args["stop"] == true {
        let mut was = false;
        app.write(|c| {
            was = make::stop(c)?;
            Ok(Value::Null)
        })?;
        return done(if was { "Stopped. What was made so far is in flashcards_proposals." } else { "Nothing was being made." }, json!({ "stopped": was }));
    }
    let text = args["text"].as_str().unwrap_or_default();
    let split = args["split"] == true;
    if outside && !split {
        return Err(tell("AI reads a text only inside the app. Use `split` for lines with two sides, or write the cards yourself and add them with `edit_flashcard`."));
    }
    let mut ask = json!({ "text": text, "kind": args["kind"], "level": args["level"] });
    if ask["kind"].is_null() {
        ask["kind"] = json!("word");
    }
    let out = app.call(if split { "make.split" } else { "make.start" }, &ask)?;
    if let Some(n) = out["waiting"].as_i64() {
        return Err(tell(format!("{n} proposed cards are in no deck yet, so nothing was made. Ask the user, then save them or drop them with `edit_flashcard_proposals`{}.", if outside { ". Dropping works only in the app" } else { "" })));
    }
    if split { proposals(app, &app.db()?) } else { done("Started. Look at flashcards_proposals until it is finished.", out) }
}

fn reading(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let (c, now) = (app.db()?, app.now());
    let made_up = sample::is_on(&c)?;
    match name {
        "flashcards_today" => {
            let v = app.call("state", &json!({}))?;
            let result = json!({ "today": v["today"], "due": v["due"], "seen_today": v["seen"], "right_today_percent": v["right"], "decks": v["decks"], "next_7_days": stats::ahead(&c, &now, None)?, "open_round": v["study"], "screen_starts_with": { "direction": v["direction"], "method": v["method"] }, "sample": made_up });
            done(format!("{} cards are due today.", v["due"]), result)
        }
        "flashcards_decks" => {
            let all = store::decks(&c, &now)?;
            done(format!("{} decks.", all.len()), json!({ "decks": all.iter().map(store::Deck::json).collect::<Vec<_>>(), "sample": made_up }))
        }
        "flashcards_cards" => {
            let deck = deck_id(&c, args)?;
            let ids = if args["often_wrong"] == true { Some(stats::often(&c, &now, deck, None)?.into_iter().map(|(id, _)| id).collect()) } else { None };
            let f = Filter { deck, find: args["find"].as_str().unwrap_or_default().into(), due_only: args["due_only"] == true, ids, sort: String::new() };
            let (cards, total) = store::cards(&c, &now, &f, args["limit"].as_u64().unwrap_or(20).clamp(1, MOST as u64) as usize)?;
            done(format!("{} of {total} cards.", cards.len()), json!({ "cards": cards.iter().map(|x| x.json(&now)).collect::<Vec<_>>(), "total": total, "sample": made_up }))
        }
        "flashcards_stats" => {
            let mut v = stats::json(&c, &now, deck_id(&c, args)?)?;
            v["sample"] = json!(made_up);
            done(format!("{} of {} answers right in the last 7 days.", v["right"], v["answered"]), v)
        }
        _ => {
            let mut v = proposals(app, &c)?;
            let m = make::json(&c, app)?;
            // The text is long, and while it is read the assistant looks again and again.
            if m["state"] != "reading" {
                v["result"]["box"] = json!({ "text": m["text"], "kind": m["kind"], "level": m["level"] });
            }
            Ok(v)
        }
    }
}

/// The deck in the call is the one the proposals are meant for from now on.
fn aim(c: &Connection, args: &Value) -> Out<()> {
    if let Some(d) = deck_id(c, args)? {
        return make::set_target(c, Some(d), None);
    }
    let name = args["deck_name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| tell("This needs `deck_id` or `deck_name`"))?;
    match store::deck_named(c, name)? {
        Some(d) => make::set_target(c, Some(d), None),
        None => make::set_target(c, None, Some(name)),
    }
}

/// Puts proposals in a deck. What is chosen on the screen stays as the person left it.
fn save(app: &App, c: &Connection, args: &Value) -> Rpc {
    aim(c, args)?;
    let ids = store::ids(&args["ids"]);
    let all = make::rows(c)?;
    if let Some(id) = ids.iter().find(|id| !all.iter().any(|r| r.id == **id)) {
        return Err(tell(format!("No proposal {id}. Find them with flashcards_proposals.")));
    }
    let more = args["allow_duplicates"] == true;
    // Without `ids`, a duplicate counts when it was chosen before it became one.
    let wanted = all.iter().filter(|r| if ids.is_empty() { r.chosen || (r.duplicate && r.before) } else { ids.contains(&r.id) });
    let (left, take): (Vec<_>, Vec<_>) = wanted.partition(|r| r.duplicate && !more);
    let skipped: Vec<Value> = left.iter().map(|r| json!({ "id": r.id, "front": r.front })).collect();
    let take: Vec<i64> = take.iter().map(|r| r.id).collect();
    if take.is_empty() && !skipped.is_empty() {
        return Err(tell("The deck has all of these cards already, so nothing was saved. Use `allow_duplicates` only when the user wants them anyway."));
    }
    let out = make::save(c, &app.now(), app, Some(&take), !ids.is_empty())?;
    if let Some(w) = out["wrong"].as_array() {
        return Err(tell(format!("Nothing was saved: proposals {} have an empty side. Correct them with `update` first.", w.iter().map(|x| x["id"].to_string()).collect::<Vec<_>>().join(", "))));
    }
    done(format!("{} cards saved in {}.", out["n"], out["name"]), json!({ "saved": out["n"], "deck_id": out["deck"], "deck_name": out["name"], "skipped_duplicates": skipped }))
}

fn change(app: &App, c: &Connection, name: &str, act: &Act, args: &Value) -> Rpc {
    let now = app.now();
    let duplicates = args["allow_duplicates"] == true;
    let deck = deck_id(c, args)?;
    let to = deck.unwrap_or_default();
    match (name, act.name) {
        (PROPOSALS, "save") => save(app, c, args),
        (PROPOSALS, "update") => {
            let all = rows(args)?
                .iter()
                .map(|v| {
                    let id = v["id"].as_i64().ok_or_else(|| tell("Each of `cards` needs its `id`"))?;
                    let there = make::rows(c)?.iter().any(|r| r.id == id);
                    if there { Ok(make::update(c, id, v)?.json()) } else { Err(tell(format!("No proposal {id}. Find them with flashcards_proposals."))) }
                })
                .collect::<Out<Vec<_>>>()?;
            done(format!("{} proposals changed.", all.len()), json!({ "proposals": all }))
        }
        (PROPOSALS, "choose_all") => {
            make::choose(c, args["chosen"].as_bool().ok_or_else(|| tell("`chosen` must be true or false"))?)?;
            proposals(app, c)
        }
        (PROPOSALS, "set_deck") => {
            aim(c, args)?;
            proposals(app, c)
        }
        (PROPOSALS, _) => {
            make::stop(c)?;
            let n = make::discard(c)?;
            done(format!("{n} proposals dropped."), json!({ "dropped": n }))
        }
        (DECK, "create") => {
            let id = store::add_deck(c, &now, args["name"].as_str().unwrap_or_default(), args["kind"].as_str().unwrap_or_default(), false)?;
            done("Deck made.", json!({ "deck_id": id }))
        }
        (DECK, "update") => {
            store::update_deck(c, to, args["name"].as_str(), args["kind"].as_str())?;
            done("Deck changed.", store::deck(c, &now, to)?.json())
        }
        (DECK, _) => {
            let (cards, answers) = store::delete_deck(c, to)?;
            done(format!("Deck removed with {cards} cards."), json!({ "cards": cards, "answers": answers }))
        }
        (CARD, "add") => {
            let rows = rows(args)?;
            let (ids, left) = store::add_cards(c, &now, to, rows, duplicates)?;
            let skipped: Vec<&Value> = left.iter().map(|n| &rows[*n]["front"]).collect();
            done(format!("{} cards added, {} skipped because the deck has them.", ids.len(), left.len()), json!({ "ids": ids, "skipped_duplicates": skipped }))
        }
        (CARD, "update") => {
            let mut all = vec![];
            for v in rows(args)? {
                let id = card(c, v["id"].as_i64().ok_or_else(|| tell("Each of `cards` needs its `id`"))?)?.id;
                all.push(store::update_card(c, id, v)?.json(&now));
            }
            done(format!("{} cards changed.", all.len()), json!({ "cards": all }))
        }
        (CARD, "move") => {
            let (n, left) = store::move_cards(c, &card_ids(c, args)?, to, duplicates)?;
            done(format!("{n} cards moved, {} left because the deck has them.", left.len()), json!({ "moved": n, "skipped_duplicates": left }))
        }
        (CARD, _) => {
            let (n, answers) = store::delete_cards(c, &card_ids(c, args)?)?;
            done(format!("{n} cards removed."), json!({ "cards": n, "answers": answers }))
        }
        (_, "add") => {
            let added = sample::load(c, &now, app)?;
            done(if added { "Made-up decks added." } else { "The made-up decks are there already." }, json!({ "added": added, "text": app.say("sample.text") }))
        }
        _ => {
            sample::clear(c)?;
            done("Everything made up is gone.", json!({ "removed": true }))
        }
    }
}

fn run(app: &Arc<App>, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    match name {
        "flashcards_today" | "flashcards_decks" | "flashcards_cards" | "flashcards_stats" | "flashcards_proposals" => return reading(app, name, args),
        "flashcards_make" => return making(app, args, outside),
        _ => {}
    }
    let act = act_of(name, args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    if name == STUDY {
        return studying(app, act.name, args);
    }
    let lang = app.env().lang;
    app.write(|c| {
        if act.asks && given != Some(&json!(plan(app, c, name, args, &lang)?.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        change(app, c, name, act, args)
    })
}

/// The screen's own faults are keys of texts for people: the assistant gets them as words.
fn plain(app: &App, f: Fault) -> Fault {
    let key = f.1.split_once('.').is_some_and(|(a, b)| ["error", "bad"].contains(&a) && !b.contains([' ', '.']));
    if key { Fault(f.0, app.env().texts.t("en", &f.1, &[])) } else { f }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card_for(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        if !act_of(name, args)?.asks {
            return Err(tell("This needs no approval."));
        }
        let plan = plan(app, &app.db()?, name, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
