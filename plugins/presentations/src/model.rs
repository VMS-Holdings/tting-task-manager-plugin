//! What is kept: decks, their slides, and the drafts they are made from. The same shapes go to the screen and into the storage.
use plugin_kit::serde_json::{Value, json};
use serde::{Deserialize, Serialize};

pub const RATIOS: [&str; 3] = ["16:9", "4:3", "grow"];
pub const AMOUNTS: [&str; 4] = ["least", "some", "much", "most"];
pub const PICTURES: [&str; 4] = ["ai", "photo", "empty", "none"];
pub const HANDLINGS: [&str; 3] = ["rewrite", "shorten", "keep"];
pub const SPLITS: [&str; 2] = ["auto", "mine"];
/// The languages a deck can be written in.
pub const DECK_LANGS: [&str; 13] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR", "de", "it", "id", "vi", "th", "tr"];
/// Every way to lay a slide out. The ones from `cols2` to `pyramid` are the forms of a `Group`.
pub const LAYOUTS: [&str; 30] = [
    "blank", "cover", "section", "body", "pic_text", "text_pic", "pic_top", "cols2", "cols3", "cols4", "pics2", "pics3", "pics4", "gallery", "boxes", "icons",
    "points", "timeline", "steps", "arrows", "numbers", "bars", "rings", "funnel", "pyramid", "quote", "table", "chart", "fold", "free",
];
pub const FORMS: [&str; 18] = [
    "cols2", "cols3", "cols4", "pics2", "pics3", "pics4", "gallery", "boxes", "icons", "points", "timeline", "steps", "arrows", "numbers", "bars", "rings", "funnel", "pyramid",
];
pub const TEXT_KINDS: [&str; 7] = ["small", "body", "large", "h4", "h3", "h2", "h1"];
pub const CHARTS: [&str; 5] = ["column", "bar", "line", "pie", "donut"];
/// lucide names drawn by `scene`.
pub const ICONS: [&str; 24] = [
    "star", "heart", "bulb", "check", "clock", "calendar", "people", "person", "money", "chart", "target", "flag", "home", "store", "book", "phone", "mail", "globe", "shield", "tool", "leaf", "bolt", "chat", "gift",
];
pub const SLIDES_MAX: usize = 500;
pub const BLOCKS_MAX: usize = 40;
pub const TEXT_MAX: usize = 5000;
pub const TITLE_MAX: usize = 500;

fn off(b: &bool) -> bool {
    !*b
}
fn none<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Letters with one look. A line break is `\n` inside `t`. Colors are 1 ink, 2 pale, 3 accent, 4 second, 5 third of the theme.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Run {
    pub t: String,
    #[serde(skip_serializing_if = "off")]
    pub b: bool,
    #[serde(skip_serializing_if = "off")]
    pub i: bool,
    #[serde(skip_serializing_if = "off")]
    pub u: bool,
    #[serde(skip_serializing_if = "off")]
    pub s: bool,
    /// The address it links to.
    #[serde(skip_serializing_if = "none")]
    pub a: String,
    #[serde(skip_serializing_if = "none")]
    pub c: u8,
    /// The color it is marked with.
    #[serde(skip_serializing_if = "none")]
    pub h: u8,
}
pub type Runs = Vec<Run>;

pub fn runs(text: &str) -> Runs {
    if text.is_empty() { vec![] } else { vec![Run { t: text.into(), ..Run::default() }] }
}
pub fn plain(runs: &[Run]) -> String {
    runs.iter().map(|r| r.t.as_str()).collect()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ListItem {
    pub runs: Runs,
    /// 0 to 3.
    pub lv: u8,
    pub done: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct GroupItem {
    pub title: Runs,
    pub text: Runs,
    /// A number as the person wrote it, such as `62%`.
    pub value: String,
    pub icon: String,
    /// A picture's id, 0 for none.
    pub pic: i64,
}

/// A picture on a slide. `pic` 0 is an empty place, seen only in the editor.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Pic {
    pub pic: i64,
    /// `cover` or `contain`.
    pub fit: String,
    /// What stays in sight when it is cut, 0 to 100.
    pub cx: u8,
    pub cy: u8,
    pub alt: String,
}
impl Default for Pic {
    fn default() -> Self {
        Pic { pic: 0, fit: "cover".into(), cx: 50, cy: 50, alt: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Kind {
    Text { kind: String, runs: Runs },
    /// `style`: dot, num or todo.
    List { style: String, items: Vec<ListItem> },
    /// `width` 25 to 100, in % of the room.
    Picture { #[serde(flatten)] pic: Pic, width: u8 },
    /// The first row is the head when `head`.
    Table { head: bool, rows: Vec<Vec<String>> },
    /// `rows[0]` holds the names of the 1 to 4 series after an empty cell, every other row a name and its values as written.
    Chart { kind: String, rows: Vec<Vec<String>> },
    Group { form: String, items: Vec<GroupItem> },
    Quote { runs: Runs, by: Runs },
    Fold { title: Runs, runs: Runs, open: bool },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Block {
    /// Unique on its slide, never used again there.
    pub id: u32,
    /// left, center or right. Empty: as the layout has it.
    #[serde(default, skip_serializing_if = "none")]
    pub align: String,
    /// The slide's `rev` when this block last changed.
    #[serde(default)]
    pub rev: i64,
    #[serde(flatten)]
    pub kind: Kind,
}

/// The big picture at a side of the slide: 37 % of its width, or 38 % of its height.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Accent {
    /// none, left, right or top.
    pub at: String,
    #[serde(flatten)]
    pub pic: Pic,
}
impl Default for Accent {
    fn default() -> Self {
        Accent { at: "none".into(), pic: Pic::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Ground {
    /// Empty: the theme's. `1` to `5`: a color of the theme. Else `#rrggbb`.
    pub color: String,
    pub pic: i64,
    /// How much of the picture the slide's color covers, 0 to 100.
    pub dim: u8,
}
impl Default for Ground {
    fn default() -> Self {
        Ground { color: String::new(), pic: 0, dim: 60 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Slide {
    /// 0 before it is saved.
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub rev: i64,
    pub layout: String,
    pub title: Runs,
    pub title_align: String,
    pub title_rev: i64,
    pub blocks: Vec<Block>,
    /// The highest block id ever used on this slide.
    pub last_block: u32,
    pub accent: Accent,
    pub ground: Ground,
    /// top, middle or bottom. Empty: as the layout has it.
    pub valign: String,
    pub hidden: bool,
    pub no_header: bool,
    pub notes: String,
    /// Pictures that have no place in the layout now.
    pub spare: Vec<i64>,
    /// Numbers the words of the person did not have.
    pub numbers: Vec<String>,
    /// wait, done, or outline (the words of the outline, because the model did not answer).
    pub state: String,
    /// What picture belongs here, in the words for a search or a drawing.
    pub picture: String,
    /// The words of the outline it will be made from, while it waits.
    #[serde(skip_serializing_if = "none")]
    pub outline: String,
}
impl Default for Slide {
    fn default() -> Self {
        Slide {
            id: 0, rev: 1, layout: "body".into(), title: vec![], title_align: String::new(), title_rev: 0, blocks: vec![], last_block: 0, accent: Accent::default(), ground: Ground::default(),
            valign: String::new(), hidden: false, no_header: false, notes: String::new(), spare: vec![], numbers: vec![], state: "done".into(), picture: String::new(),
            outline: String::new(),
        }
    }
}
impl Slide {
    /// Adds a block at the end with a new id.
    pub fn push(&mut self, kind: Kind) -> &mut Block {
        self.last_block += 1;
        self.blocks.push(Block { id: self.last_block, align: String::new(), rev: self.rev, kind });
        self.blocks.last_mut().expect("just added")
    }
    /// For the screen: with `id` and `rev`.
    pub fn json(&self) -> Value {
        let mut v = json!(self);
        v["id"] = json!(self.id);
        v["rev"] = json!(self.rev);
        v
    }
}

/// One of the six places at the top and the bottom: `tl tc tr bl bc br`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Corner {
    /// text, picture, number, or empty.
    pub kind: String,
    pub text: String,
    pub pic: i64,
    /// Height of the picture, 1 to 4.
    pub size: u8,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Header {
    pub tl: Corner,
    pub tc: Corner,
    pub tr: Corner,
    pub bl: Corner,
    pub bc: Corner,
    pub br: Corner,
    /// The number of the first slide, 0 to 9999.
    pub from: u16,
    pub skip_first: bool,
    pub skip_last: bool,
}
impl Default for Header {
    fn default() -> Self {
        Header { tl: Corner::default(), tc: Corner::default(), tr: Corner::default(), bl: Corner::default(), bc: Corner::default(), br: Corner::default(), from: 1, skip_first: false, skip_last: false }
    }
}

/// What holds for every slide of a deck.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Look {
    pub ratio: String,
    pub theme: String,
    pub lang: String,
    pub amount: String,
    pub header: Header,
}
impl Default for Look {
    fn default() -> Self {
        Look { ratio: "16:9".into(), theme: "paper".into(), lang: "en".into(), amount: "some".into(), header: Header::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    pub id: i64,
    pub rev: i64,
    pub title: String,
    pub look: Look,
    pub starred: bool,
    pub sample: bool,
    pub draft: i64,
    pub created: i64,
    pub edited: i64,
    pub trashed: Option<i64>,
    pub slides: Vec<Slide>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Draft {
    /// topic, text or file.
    pub way: String,
    pub input: String,
    pub count: u16,
    pub split: String,
    pub handling: String,
    pub amount: String,
    pub tone: String,
    pub audience: String,
    pub extra: String,
    pub lang: String,
    pub ratio: String,
    pub pictures: String,
    pub theme: String,
    /// A file name or an address the words came from.
    pub source: String,
}
impl Default for Draft {
    fn default() -> Self {
        Draft {
            way: "topic".into(), input: String::new(), count: 8, split: "auto".into(), handling: "rewrite".into(), amount: "some".into(), tone: String::new(), audience: String::new(), extra: String::new(),
            lang: "en".into(), ratio: "16:9".into(), pictures: "ai".into(), theme: "paper".into(), source: String::new(),
        }
    }
}
