//! The arguments of the tools that change things.
use crate::model::*;
use crate::{check, llm, rules, themes};
use plugin_kit::serde_json::{Value, json};

fn themes() -> Vec<&'static str> {
    themes::THEMES.iter().map(|t| t.id).collect()
}

fn ids(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": SLIDES_MAX, "description": what })
}

pub fn draft() -> Value {
    let text = json!({ "type": "string", "maxLength": rules::ITEM_MAX, "description": "The first line is the title of the slide, every following line a point beginning with `- `. Two spaces in front for each level. `Name: 40%` on every point gives a chart." });
    json!({
        "draft": { "type": "integer", "description": "Id from presentations_drafts." },
        "item": { "type": "integer", "description": "Id of an item of the outline." },
        "after": { "type": "integer", "description": "Id of an item, 0 for the beginning." },
        "text": text,
        "texts": { "type": "array", "items": text, "minItems": 1, "maxItems": 50 },
        "outline": { "type": "array", "items": text, "minItems": 1, "maxItems": rules::ITEMS_MAX },
        "settings": { "type": "object", "additionalProperties": false, "properties": {
            "way": { "type": "string", "enum": ["topic", "text"], "description": "Whether `input` is a topic of one line (the default) or a whole text." },
            "input": { "type": "string", "maxLength": check::INPUT_MAX, "description": "The topic, at most 500 letters, or the text. A line `---` in a text begins a new slide when `split` is `mine`." },
            "count": { "type": "integer", "minimum": 1, "maximum": rules::COUNT_MAX, "description": "How many slides. Default 8." },
            "split": { "type": "string", "enum": SPLITS }, "handling": { "type": "string", "enum": HANDLINGS, "description": "What happens to a text: rewritten, shortened, or kept word for word." },
            "amount": { "type": "string", "enum": AMOUNTS, "description": "Words on a slide." },
            "tone": { "type": "string", "maxLength": check::TONE_MAX }, "audience": { "type": "string", "maxLength": check::TONE_MAX }, "extra": { "type": "string", "maxLength": check::EXTRA_MAX, "description": "More instructions." },
            "lang": { "type": "string", "enum": DECK_LANGS, "description": "Language of the deck." }, "ratio": { "type": "string", "enum": RATIOS }, "theme": { "type": "string", "enum": themes() },
            "pictures": { "type": "string", "enum": PICTURES, "description": "Simple drawings by the AI, photos of Wikimedia Commons, empty places, or none." },
        } },
    })
}

pub fn deck() -> Value {
    let corner = json!({ "type": "object", "additionalProperties": false, "properties": { "kind": { "type": "string", "enum": ["", "text", "number"] }, "text": { "type": "string", "maxLength": 100 } } });
    json!({
        "deck": { "type": "integer", "description": "Id from presentations_find." }, "decks": ids("Ids from presentations_find."), "title": { "type": "string", "maxLength": TITLE_MAX }, "favorite": { "type": "boolean" },
        "language": { "type": "string", "enum": DECK_LANGS }, "theme": { "type": "string", "enum": themes() }, "ratio": { "type": "string", "enum": RATIOS, "description": "`grow`: each slide gets as high as its words need." },
        "header": { "type": "object", "additionalProperties": false, "description": "Only the places that change: tl tc tr at the top, bl bc br at the bottom. An empty `kind` clears a place.", "properties": {
            "tl": corner, "tc": corner, "tr": corner, "bl": corner, "bc": corner, "br": corner, "from": { "type": "integer", "minimum": 0, "maximum": 9999, "description": "Number of the first slide." }, "skip_first": { "type": "boolean" }, "skip_last": { "type": "boolean" },
        } },
    })
}

pub fn slide() -> Value {
    let layouts: Vec<&str> = LAYOUTS.into_iter().filter(|l| *l != "free").collect();
    let mut words = llm::slide_schema(&[]);
    if let Some(o) = words.as_object_mut() {
        o.remove("required");
    }
    words["properties"]["layout"]["enum"] = json!(layouts);
    if let Some(o) = words["properties"]["items"]["items"].as_object_mut() {
        o.remove("required");
    }
    words["description"] = json!("The words of a slide. `text`: paragraphs. `points`: a list, two spaces in front for each level, `[ ] ` for things to do. `items`: the parts of layouts such as cols3, timeline or numbers, with figures in `value`. `quote` with `by`. `rows`: a table, or a chart when `chart` names its kind: the first row is an empty cell and the names of the series. `notes` for the speaker.");
    json!({
        "deck": { "type": "integer", "description": "Id from presentations_find." }, "slide": { "type": "integer", "description": "Id from presentations_slides." }, "slides": ids("Ids from presentations_slides."),
        "after": { "type": "integer", "description": "Id of a slide, 0 for the beginning." }, "to": { "type": "integer", "description": "Id of the deck that gets the copies." }, "content": words,
        "blocks": { "type": "array", "items": { "type": "object" }, "maxItems": BLOCKS_MAX, "description": "Blocks as presentations_slides gives them with `detail`. One with a known `id` takes the place of that block, one with `id` 0 is added at the end, `{\"id\": 3, \"delete\": true}` removes one. Formatted words are lists of runs: {\"t\": \"words\", \"b\": true, \"i\": true, \"u\": true, \"s\": true, \"a\": \"https://…\", \"c\": 3, \"h\": 4}; `c` and `h` are the color and the marker: 1 ink, 2 pale, 3 accent, 4 second, 5 third." },
        "layout": { "type": "string", "enum": layouts },
        "background": { "type": "object", "additionalProperties": false, "properties": {
            "color": { "type": "string", "description": "`1` to `5` for a color of the theme, `#rrggbb`, or empty for the theme's own." }, "dim": { "type": "integer", "minimum": 0, "maximum": 100, "description": "How much of a background picture the color covers, in %." },
            "remove_picture": { "type": "boolean" }, "picture_place": { "type": "string", "enum": ["none", "left", "right", "top"], "description": "Where the big picture stands." }, "words_at": { "type": "string", "enum": ["", "top", "middle", "bottom"] }, "no_header": { "type": "boolean", "description": "Leaves out header and footer on these slides." },
        } },
        "hidden": { "type": "boolean" }, "block": { "type": "integer", "description": "Id of a block, from presentations_slides with `detail`." },
        "part": { "type": "string", "description": "Which place: `accent` for the big picture (the default), `background`, `b3` for picture block 3, `b3.i0` for the first item of group block 3." },
        "words": { "type": "string", "maxLength": 500, "description": "What the picture shows. For a search 1 to 4 English words." }, "url": { "type": "string", "description": "Address of a picture, in place of `words`." },
    })
}

pub fn photos() -> Value {
    json!({ "draft": { "type": "integer", "description": "Id from presentations_drafts." }, "deck": { "type": "integer", "description": "Id from presentations_find." } })
}

pub fn suggestion() -> Value {
    json!({
        "deck": { "type": "integer" }, "slides": { "type": "array", "items": { "type": "integer" }, "description": "Ids of the slides it is about. Without them, the whole deck." },
        "words": { "type": "string", "maxLength": crate::ask::WORDS_MAX, "description": "What to change, in your own words." }, "quick": { "type": "string", "enum": ["improve", "spelling", "translate", "longer", "shorter", "simpler", "fit"], "description": "`fit` shortens or parts slides that are too full." },
        "language": { "type": "string", "enum": DECK_LANGS, "description": "For translate." }, "add_after": { "type": "integer", "description": "Writes new slides after this one, 0 for the beginning." }, "count": { "type": "integer", "minimum": 1, "maximum": 5 },
        "force": { "type": "boolean", "description": "Accepts it although the slides have changed since." },
    })
}
