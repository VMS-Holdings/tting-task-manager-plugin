//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, or sends words to the web,
//! shows a card first.
mod act;
mod props;
mod run;

pub use act::plan;
pub use run::run;

use plugin_kit::Table;
use plugin_kit::serde_json::json;
use plugin_kit::tools::{Act, Edit, Tool};

const DRAFTS: &str = "presentations_drafts";
const EDIT_DRAFT: &str = "presentations_edit_draft";
const FIND: &str = "presentations_find";
const EDIT: &str = "presentations_edit";
const SLIDES: &str = "presentations_slides";
const EDIT_SLIDE: &str = "presentations_edit_slide";
const MAKE: &str = "presentations_make";
const MAKE_PHOTOS: &str = "presentations_make_with_photos";
const PROGRESS: &str = "presentations_progress";
const STOP: &str = "presentations_stop";
const SUGGESTIONS: &str = "presentations_suggestions";
const EDIT_SUGGESTION: &str = "presentations_edit_suggestion";
const VERSIONS: &str = "presentations_versions";
const EDIT_VERSION: &str = "presentations_edit_version";
const UNDO: &str = "presentations_undo";
const READ_PAGE: &str = "presentations_read_page";
const EXPORT: &str = "presentations_export";
const SAMPLE: &str = "presentations_sample";

const fn table(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str]) -> Table {
    Table { name, reads, changes, why: "" }
}

pub const DATA: &[Table] = &[
    table("drafts", &[DRAFTS], &[EDIT_DRAFT, MAKE, READ_PAGE, UNDO, SAMPLE]),
    table("outline_items", &[DRAFTS], &[EDIT_DRAFT, MAKE, UNDO, SAMPLE]),
    table("decks", &[FIND], &[EDIT, MAKE, MAKE_PHOTOS, EDIT_VERSION, UNDO, SAMPLE]),
    table("slides", &[SLIDES], &[EDIT_SLIDE, MAKE, MAKE_PHOTOS, EDIT_SUGGESTION, EDIT_VERSION, UNDO, SAMPLE]),
    table("pictures", &[SLIDES], &[EDIT_SLIDE, MAKE, MAKE_PHOTOS, SAMPLE]),
    table("suggestions", &[SUGGESTIONS], &[EDIT_SUGGESTION]),
    table("versions", &[VERSIONS], &[EDIT_VERSION]),
    Table { name: "changes", reads: &[], changes: &[UNDO], why: "The log that undo works from: what each change was before and after. The deck itself says how it is now." },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("start", "Names of themes, layouts and limits for the screen to draw its choices. The arguments of the tools name the same ones."),
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("covers", "The first slides as pictures. An assistant reads the words of a slide with presentations_slides."),
    ("count.step", "Which number of slides comes next when a person presses + or -. A tool takes the number itself."),
    ("deck.look", "Shows another theme before the person decides. A tool sets it, and that can be undone."),
    ("slide.layouts", "Small pictures of every layout for a person to choose from. set_layout says which ones fit when one does not."),
    ("picture.get", "The bytes of a picture. presentations_slides says what each picture shows."),
    ("picture.take", "Puts in one photo of a search the person has allowed and looked through. find_picture searches and puts in."),
    ("upload", "A file from the person's computer: only the person can choose it."),
    ("picture.add", "A picture from the person's computer: only the person can choose it."),
    ("file.read", "A file from the person's computer: only the person can choose it. A text the assistant has goes in with `add`."),
];

pub const ALSO_ASKS: &[&str] = &[];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: DRAFTS,
        does: "The drafts: what decks are made from and how far they got. With `draft`, all of one: its settings and every item of its outline with its id.",
        reads: true,
        props: || json!({ "draft": { "type": "integer", "description": "Id of one draft. Without it, a list of 50, the last edited first." }, "skip": { "type": "integer", "minimum": 0, "description": "Drafts to pass over in the list." } }),
        need: &[],
        covers: &["draft.get"],
    },
    Tool {
        name: FIND,
        does: "The decks, 60 at a time. With `deck`, one of them: theme, ratio, header and footer, number of slides, and the slides whose words do not fit.",
        reads: true,
        props: || {
            json!({
                "deck": { "type": "integer", "description": "Id of one deck." }, "find": { "type": "string", "description": "Words of the title." },
                "sort": { "type": "string", "enum": ["edited", "created", "title"] }, "show": { "type": "string", "enum": ["all", "starred", "trash"] }, "skip": { "type": "integer", "minimum": 0, "description": "Decks to pass over." },
            })
        },
        need: &[],
        covers: &["decks", "deck.get", "recent"],
    },
    Tool {
        name: SLIDES,
        does: "The slides of a deck in their order, 20 at a time: id, layout, words, notes for the speaker, what the pictures show, and `check_numbers`, figures that were not in what the person gave. With `detail` also every block with its id and formatting, to change with presentations_edit_slide.",
        reads: true,
        props: || json!({ "deck": { "type": "integer" }, "from": { "type": "integer", "minimum": 0, "description": "Slides to pass over." }, "detail": { "type": "boolean" } }),
        need: &["deck"],
        covers: &["slides.view", "picture.info"],
    },
    Tool {
        name: MAKE,
        does: "Starts to make an outline or slides and answers at once; presentations_progress says how far it is. `outline`: from the topic or text of a draft. `slides`: a new deck from the outline of a draft. `continue`: the slides of a deck that are still waiting. The words go to the AI model connected to the app. A draft that takes photos from the web needs presentations_make_with_photos for its slides.",
        reads: false,
        props: || {
            json!({
                "what": { "type": "string", "enum": ["outline", "slides", "continue"] }, "draft": { "type": "integer", "description": "For outline and slides." }, "deck": { "type": "integer", "description": "For continue." },
                "ai": { "type": "boolean", "description": "false makes it at once by simple rules, without a model. Default true." },
            })
        },
        need: &["what"],
        covers: &["draft.outline", "make"],
    },
    Tool {
        name: PROGRESS,
        does: "How far outlines, slides, edits, pictures, pages and exports are that were started, the newest first. `state`: running, done, failed or stopped. `waiting` lists decks with slides still to be made.",
        reads: true,
        props: || json!({ "key": { "type": "string", "description": "Only this job, such as `make:12`." } }),
        need: &[],
        covers: &["job"],
    },
    Tool {
        name: STOP,
        does: "Stops what is being made. Finished slides stay, the others show the words of the outline.",
        reads: false,
        props: || json!({ "key": { "type": "string", "description": "From presentations_progress, such as `make:12`." } }),
        need: &["key"],
        covers: &["job.stop"],
    },
    Tool {
        name: SUGGESTIONS,
        does: "The change the AI suggested for a deck and that nobody has accepted or discarded yet, with the words before and after.",
        reads: true,
        props: || json!({ "deck": { "type": "integer" } }),
        need: &["deck"],
        covers: &["suggestion"],
    },
    Tool {
        name: VERSIONS,
        does: "The earlier versions of a deck. With `version`, the words of its slides, 20 at a time.",
        reads: true,
        props: || json!({ "deck": { "type": "integer" }, "version": { "type": "integer" }, "from": { "type": "integer", "minimum": 0, "description": "Slides of the version to pass over." } }),
        need: &[],
        covers: &["versions", "version.view"],
    },
    Tool {
        name: UNDO,
        does: "Takes back the last change of a deck or a draft, or does it again.",
        reads: false,
        props: || json!({ "deck": { "type": "integer" }, "draft": { "type": "integer" }, "redo": { "type": "boolean", "description": "Do again what was taken back." } }),
        need: &[],
        covers: &["undo", "redo"],
    },
    Tool {
        name: EXPORT,
        does: "Saves a deck as a file: `pdf` to send or print, `pptx` to go on in another program, `png` pictures. Hidden slides are left out of pdf and png unless named.",
        reads: false,
        props: || {
            json!({
                "deck": { "type": "integer" }, "format": { "type": "string", "enum": ["pdf", "pptx", "png"] }, "slides": { "type": "string", "description": "Such as `1-3, 5`, counted from 1 in the order of the deck. Without it, all. At most 100." },
                "quality": { "type": "integer", "minimum": 1, "maximum": 3, "description": "Size of the pictures: 1 small, 2 normal, 3 largest." },
            })
        },
        need: &["deck", "format"],
        covers: &["export", "export.check"],
    },
];

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_DRAFT,
        does: "Changes the drafts: the words and settings a deck is made from, and its outline. Everything can be undone.",
        props: props::draft,
        acts: &[
            act("add", "A new draft. `settings.input` holds the topic, or the text when `settings.way` is `text`.", &["settings"], &["draft.save"]),
            act("set", "Changes settings of a draft.", &["draft", "settings"], &["draft.save"]),
            act("set_outline", "Writes the whole outline anew, one text for each slide.", &["draft", "outline"], &[]),
            act("add_item", "A new item after the item `after`, 0 for the beginning.", &["draft", "after", "text"], &["item.add"]),
            act("change_item", "The whole new text of one item.", &["draft", "item", "text"], &["item.set"]),
            act("split_item", "One item becomes several, one for each of `texts`.", &["draft", "item", "texts"], &["item.split"]),
            act("merge_item", "Joins an item with the one above it.", &["draft", "item"], &["item.merge"]),
            act("move_item", "Puts an item after the item `after`, 0 for the beginning.", &["draft", "item", "after"], &["item.move"]),
            act("delete_item", "Removes an item.", &["draft", "item"], &["item.delete"]),
            act("delete", "Removes a draft. Decks made from it stay.", &["draft"], &["draft.delete"]),
            act("restore", "Brings back a removed draft, within 7 days.", &["draft"], &["draft.restore"]),
        ],
    },
    Edit {
        name: EDIT,
        does: "Changes whole decks.",
        props: props::deck,
        acts: &[
            act("add_blank", "A new deck with an empty cover, in the language `language`.", &["language"], &["deck.blank"]),
            act("rename", "Gives a deck a title.", &["deck", "title"], &["deck.set"]),
            act("duplicate", "Copies a deck.", &["deck"], &["deck.duplicate"]),
            act("favorite", "Marks a deck as a favorite or takes the mark away.", &["deck", "favorite"], &["deck.set"]),
            act("set_look", "Sets the theme, the ratio, or both. The words stay.", &["deck", "theme", "ratio"], &["deck.set"]),
            act("set_header", "Sets what stands at the top and the bottom of every slide.", &["deck", "header"], &["deck.set"]),
            act("trash", "Puts decks into the trash.", &["decks"], &["deck.trash"]),
            act("restore", "Takes decks out of the trash.", &["decks"], &["deck.restore"]),
            asking("purge", "Removes decks for good, with their earlier versions. This cannot be undone.", &["decks"], &["deck.purge"]),
        ],
    },
    Edit {
        name: EDIT_SLIDE,
        does: "Changes the slides of a deck. Slides are named by their id from presentations_slides. Everything can be undone with presentations_undo.",
        props: props::slide,
        acts: &[
            act("add", "A new slide after the slide `after`, 0 for the beginning.", &["deck", "after", "content"], &["slide.add"]),
            act("change", "Changes the words of a slide. `content` holds only the fields that change, `blocks` changes single blocks and their formatting. One of the two is enough.", &["deck", "slide", "content", "blocks"], &["slide.part", "slide.block"]),
            act("set_layout", "Lays the same words out in another way.", &["deck", "slide", "layout"], &["slide.layout"]),
            act("set_background", "Sets the background, the place of the big picture and where the words stand.", &["deck", "slides", "background"], &["slide.set"]),
            act("move", "Puts slides after the slide `after`, 0 for the beginning.", &["deck", "slides", "after"], &["slide.move"]),
            act("duplicate", "Copies slides within the deck.", &["deck", "slides"], &["slide.duplicate"]),
            act("copy_to", "Copies slides to the deck `to`, after its slide `after`.", &["deck", "slides", "to", "after"], &["slide.copy"]),
            act("hide", "Hides slides from the presentation or shows them again.", &["deck", "slides", "hidden"], &["slide.set"]),
            act("split", "Everything from the block `block` on goes to a new slide.", &["deck", "slide", "block"], &["slide.split"]),
            act("merge", "Joins a slide with the one above it.", &["deck", "slide"], &["slide.merge"]),
            act("delete", "Removes slides.", &["deck", "slides"], &["slide.delete"]),
            act("confirm_numbers", "The person has checked the figures in `check_numbers`: takes the mark away.", &["deck", "slides"], &["slide.set"]),
            act("remove_picture", "Takes a picture off its place.", &["deck", "slide", "part"], &["slide.set"]),
            act("draw_picture", "Has the connected AI draw a simple picture for a place. Starts at once, presentations_progress says when it is there.", &["deck", "slide", "part", "words"], &["picture.draw"]),
            asking("find_picture", "Puts a picture of the web in a place: the first photo Wikimedia Commons finds for `words`, or the picture at `url`.", &["deck", "slide", "part", "words", "url"], &["picture.search", "picture.from_url"]),
        ],
    },
    Edit {
        name: MAKE_PHOTOS,
        does: "Makes slides like presentations_make, for drafts whose pictures are photos: for each picture a few search words go to Wikimedia Commons. Answers at once, presentations_progress says how far it is.",
        props: props::photos,
        acts: &[
            asking("slides", "A new deck from the outline of a draft.", &["draft"], &["make"]),
            asking("continue", "The slides of a deck that are still waiting.", &["deck"], &["make"]),
        ],
    },
    Edit {
        name: EDIT_SUGGESTION,
        does: "Has the connected AI suggest a change of slides, and accepts or discards what it suggested. Nothing changes before it is accepted, and then it can be undone.",
        props: props::suggestion,
        acts: &[
            act("ask", "Asks for a change in `words`, or for one of the usual ones in `quick`. A new suggestion takes the place of the last. To write new slides give `add_after` and `count`.", &["deck", "slides", "words", "quick", "language", "add_after", "count"], &["ask"]),
            act("accept", "Takes the suggestion over into the deck.", &["deck", "force"], &["suggestion.take"]),
            act("discard", "Throws the suggestion away.", &["deck"], &["suggestion.drop"]),
        ],
    },
    Edit {
        name: EDIT_VERSION,
        does: "Goes back to an earlier version of a deck.",
        props: || json!({ "version": { "type": "integer", "description": "Id from presentations_versions." } }),
        acts: &[
            act("restore", "The deck becomes that version again. How it is now is kept as a version, too.", &["version"], &["version.restore"]),
            act("copy", "Makes a new deck from that version.", &["version"], &["version.copy"]),
        ],
    },
    Edit {
        name: READ_PAGE,
        does: "Brings the words of a web page into a draft.",
        props: || json!({ "url": { "type": "string", "description": "Begins with http:// or https://." }, "draft": { "type": "integer", "description": "Whose text it takes the place of. Without it, a new draft." } }),
        acts: &[asking("read", "Opens the address and puts its text into the draft. Starts at once, presentations_progress says when it is there and names the draft.", &["url", "draft"], &["page.read"])],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up decks to look around in.",
        props: || json!({}),
        acts: &[
            act("load", "Adds two made-up decks and a draft.", &[], &["sample.load"]),
            act("clear", "Removes them. A deck the person has changed stays and loses the mark.", &[], &["sample.clear"]),
        ],
    },
];
