//! A resume as it is kept: what the person wrote, and how it looks on paper.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Every section, in the order a new resume has them on paper.
pub const KINDS: [&str; 13] = [
    "summary", "experience", "projects", "education", "certifications", "coursework", "involvement", "awards", "publications", "skills", "references", "military", "agents",
];
pub const SHOWN_AT_FIRST: [&str; 4] = ["summary", "experience", "education", "skills"];
pub const BY_DATE_AT_FIRST: [&str; 6] = ["experience", "projects", "education", "certifications", "coursework", "involvement"];
/// These have no date to sort by.
pub const NO_DATES: [&str; 3] = ["summary", "skills", "references"];

/// The fields of one entry, in form order. `*` at the end marks the ones that must not be empty.
pub fn fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "experience" => &["role", "company*", "start", "end", "place", "about"],
        "projects" => &["title*", "org", "start", "end", "url"],
        "education" => &["degree*", "school", "place", "year", "minor", "gpa"],
        "certifications" => &["name*", "issuer", "year"],
        "coursework" => &["name*", "school", "year", "skill"],
        "involvement" => &["role*", "org*", "start", "end", "place"],
        "awards" => &["name*", "issuer*", "year"],
        "publications" => &["type*", "title*", "venue", "year"],
        "skills" => &["text*"],
        "references" => &["name*", "phone", "email*", "relation*", "company", "title"],
        "military" => &["rank*", "branch*", "start", "end", "place"],
        "agents" => &["name*", "year", "skill"],
        _ => &[],
    }
}

/// Entries of these sections have sentences (`did`).
pub fn has_did(kind: &str) -> bool {
    !matches!(kind, "summary" | "skills" | "references")
}

/// Which field stands in which place on paper: front, back, start, end, place.
pub fn roles(kind: &str) -> [&'static str; 5] {
    match kind {
        "experience" => ["role", "company", "start", "end", "place"],
        "projects" => ["title", "org", "start", "end", "url"],
        "education" => ["degree", "school", "year", "", "place"],
        "certifications" | "awards" => ["name", "issuer", "year", "", ""],
        "coursework" => ["name", "school", "year", "", ""],
        "involvement" => ["role", "org", "start", "end", "place"],
        "publications" => ["title", "venue", "year", "", "type"],
        "references" => ["name", "company", "", "", ""],
        "military" => ["rank", "branch", "start", "end", "place"],
        "agents" => ["name", "skill", "year", "", ""],
        _ => ["", "", "", "", ""],
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub on: bool,
    pub title: String,
    pub company: String,
    pub post: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub rev: i64,
    pub name: String,
    /// 0 intern … 6 executive.
    pub level: i64,
    /// The language the resume is written in. Not the language of the screen.
    pub lang: String,
    pub target: Target,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Contact {
    pub rev: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    /// What comes after `linkedin.com/in/`.
    pub linkedin: String,
    pub website: String,
    pub title: String,
    pub country: String,
    pub state: String,
    pub city: String,
    pub hide_country: bool,
    pub hide_state: bool,
    pub hide_city: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub rev: i64,
    /// Rich text (`rich.rs`).
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: i64,
    pub rev: i64,
    pub hidden: bool,
    /// Off: `about` of an experience is kept and stays off the paper.
    pub about_on: bool,
    /// Plain text by field name. Dates are `2023-03`, `2023`, `now` or what the person typed.
    pub f: BTreeMap<String, String>,
    /// Sentences as rich text.
    pub did: Vec<String>,
    /// The row of another plugin it was taken from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<From>,
    /// In a copy of a resume: the `exchange::own_id` of the entry it was copied from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub root: String,
    /// Made up, and not changed since the sample was copied.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sample: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct From {
    pub plugin: String,
    pub id: String,
}

impl Entry {
    pub fn get(&self, field: &str) -> &str {
        self.f.get(field).map_or("", |s| s.trim())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Section {
    pub kind: String,
    pub rev: i64,
    /// Empty: the usual title in the resume's language.
    pub title: String,
    pub shown: bool,
    pub by_date: bool,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub rev: i64,
    /// A key of `paper::looks::TEMPLATES`.
    pub template: String,
    /// `serif` `sans` `classic` `round` `hand` `typewriter` `mono`
    pub font: String,
    /// In pt, 6 to 16 by 0.5.
    pub size: f64,
    pub line: f64,
    pub gap: f64,
    pub accent: String,
    pub ink: String,
    pub rule: bool,
    pub indent: bool,
    pub icons: bool,
    /// `letter` or `a4`
    pub paper: String,
    pub promo: bool,
    pub photo: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            rev: 0,
            template: "basic".into(),
            font: "serif".into(),
            size: 9.0,
            line: 1.5,
            gap: 1.0,
            accent: "#2e3d50".into(),
            ink: "#2e3d50".into(),
            rule: true,
            indent: false,
            icons: true,
            paper: "a4".into(),
            promo: false,
            photo: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    pub about: About,
    pub contact: Contact,
    pub summary: Summary,
    /// All 13, in paper order.
    pub sections: Vec<Section>,
    pub look: Look,
    /// The last number given to an entry or a rev of this resume.
    pub last: i64,
}

/// Chinese, Japanese and Korean paper starts a little larger.
pub fn is_cjk(lang: &str) -> bool {
    matches!(lang, "ko" | "ja" | "zh-Hans")
}

pub fn first_size(lang: &str) -> f64 {
    if is_cjk(lang) { 10.0 } else { 9.0 }
}

impl Doc {
    pub fn new(name: &str, level: i64, lang: &str) -> Self {
        let sections = KINDS
            .iter()
            .map(|k| Section { kind: k.to_string(), shown: SHOWN_AT_FIRST.contains(k), by_date: BY_DATE_AT_FIRST.contains(k), ..Section::default() })
            .collect();
        let look = Look { size: first_size(lang), paper: if lang == "en" { "letter" } else { "a4" }.into(), ..Look::default() };
        Doc { about: About { name: name.into(), level, lang: lang.into(), ..About::default() }, sections, look, ..Doc::default() }
    }

    pub fn section(&self, kind: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.kind == kind)
    }

    pub fn section_mut(&mut self, kind: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.kind == kind)
    }
}
