//! The 18 templates and what can be chosen by hand.
use crate::doc::{Look, first_size};

/// How the name, the titles and the entries are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// front / back ······ dates, place
    TwoLines,
    /// front | back | place | dates
    OneLine,
    /// front | back / dates, place. The name and the fronts in the accent color.
    Left,
    /// One line, a large name, a stripe on top of each page.
    Stripe,
    /// Two lines under titles on a band.
    Band,
    /// One line under titles on a band.
    BandOneLine,
    /// back ······ place / front ······ dates, titles in the middle
    Center,
    /// Like `Center` with a line under each title, indented.
    Academic,
    /// front and dates in a left column
    Columns,
}

pub struct Template {
    pub key: &'static str,
    pub group: &'static str,
    pub plan: Plan,
    pub font: &'static str,
    pub accent: &'static str,
    pub ink: &'static str,
}

const NAVY: &str = "#2e3d50";
const BLACK: &str = "#000000";

const fn t(key: &'static str, group: &'static str, plan: Plan, font: &'static str, accent: &'static str, ink: &'static str) -> Template {
    Template { key, group, plan, font, accent, ink }
}

pub const TEMPLATES: [Template; 18] = [
    t("basic", "simple", Plan::TwoLines, "serif", NAVY, NAVY),
    t("neat", "simple", Plan::TwoLines, "sans", BLACK, BLACK),
    t("formal", "simple", Plan::Center, "classic", BLACK, BLACK),
    t("academic", "simple", Plan::Academic, "classic", BLACK, BLACK),
    t("center", "simple", Plan::Center, "sans", NAVY, NAVY),
    t("blue", "clear", Plan::Left, "sans", "#3c78d8", BLACK),
    t("black", "clear", Plan::Left, "sans", BLACK, BLACK),
    t("book", "clear", Plan::Left, "classic", BLACK, BLACK),
    t("green", "clear", Plan::Left, "round", "#5cc880", NAVY),
    t("navy", "clear", Plan::Left, "serif", NAVY, NAVY),
    t("compact", "compact", Plan::OneLine, "serif", NAVY, NAVY),
    t("compact_sans", "compact", Plan::OneLine, "sans", BLACK, BLACK),
    t("compact_band", "compact", Plan::BandOneLine, "round", "#3c78d8", NAVY),
    t("stripe", "creative", Plan::Stripe, "sans", "#3a2ef5", BLACK),
    t("band", "creative", Plan::Band, "round", "#3c78d8", NAVY),
    t("columns", "creative", Plan::Columns, "sans", NAVY, NAVY),
    t("columns_orange", "creative", Plan::Columns, "round", "#ee792f", BLACK),
    t("typewriter", "creative", Plan::OneLine, "typewriter", BLACK, BLACK),
];

pub const FONTS: [&str; 7] = ["serif", "sans", "classic", "round", "hand", "typewriter", "mono"];
pub const ACCENTS: [&str; 12] =
    ["#3a2ef5", "#3c78d8", "#5cc880", "#77f3ab", "#eb4e4a", "#ed6f76", "#e94bac", "#a533f6", "#ee792f", "#f19b42", NAVY, BLACK];
pub const INKS: [&str; 2] = [NAVY, BLACK];

pub fn template(key: &str) -> &'static Template {
    TEMPLATES.iter().find(|t| t.key == key).unwrap_or(&TEMPLATES[0])
}

/// The template's own font, colors and spacing. Paper size, icons, photo and promotions stay as they are.
pub fn apply(look: &mut Look, key: &str, lang: &str) -> bool {
    let Some(t) = TEMPLATES.iter().find(|t| t.key == key) else { return false };
    let academic = t.plan == Plan::Academic;
    *look = Look {
        template: t.key.into(),
        font: t.font.into(),
        size: first_size(lang),
        line: 1.5,
        gap: 1.0,
        accent: t.accent.into(),
        ink: t.ink.into(),
        rule: !academic,
        indent: academic,
        ..look.clone()
    };
    true
}
