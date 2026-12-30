//! A made-up person's resume, to look around with.
use crate::doc::{Doc, Entry};
use crate::paper;
use crate::rich;
use crate::text::Texts;

/// The level that lets a resume run to two pages.
const LEVEL: i64 = 4;

pub fn resume(texts: &Texts, lang: &str) -> Doc {
    // Every language needs a text for every key. `-` says there is none, like a country without states.
    let t = |key: &str| Some(texts.t(lang, &format!("sample.{key}"), &[])).filter(|v| v != "-").unwrap_or_default();
    let mut doc = Doc::new(&t("resume"), LEVEL, lang);
    let c = &mut doc.contact;
    (c.name, c.email, c.phone, c.linkedin) = (t("contact.name"), t("contact.email"), t("contact.phone"), t("contact.linkedin"));
    (c.title, c.country, c.state, c.city) = (t("contact.title"), t("contact.country"), t("contact.state"), t("contact.city"));
    doc.summary.text = rich::from_plain(&t("summary"));

    let mut add = |kind: &str, f: &[(&str, String)], did: &[&str]| {
        doc.last += 1;
        let e = Entry {
            id: doc.last,
            f: f.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.clone())).collect(),
            did: did.iter().map(|k| rich::from_plain(&t(k))).collect(),
            ..Entry::default()
        };
        if let Some(s) = doc.section_mut(kind) {
            s.shown = true;
            s.entries.push(e);
        }
    };
    let day = |s: &str| s.to_string();
    let job = |role: &str, company: &str, place: &str, start: &str, end: &str| [("role", t(role)), ("company", t(company)), ("place", t(place)), ("start", day(start)), ("end", day(end))];
    add("experience", &job("job1.role", "job1.company", "job1.place", "2023-03", "now"), &["job1.did1", "job1.did2", "job1.did3", "job1.did4"]);
    add("experience", &job("job2.role", "job1.company", "job1.place", "2020-06", "2023-02"), &["job2.did1", "job2.did2", "job2.did3"]);
    add("experience", &job("job3.role", "job3.company", "job3.place", "2018-01", "2020-05"), &["job3.did1", "job3.did2", "job3.did3"]);
    let project = [("title", t("project.title")), ("org", t("project.org")), ("start", day("2022-04")), ("end", day("2022-09"))];
    add("projects", &project, &["project.did1", "project.did2"]);
    let school = ["degree", "school", "place", "minor", "gpa"].map(|k| (k, t(&format!("school.{k}"))));
    add("education", &[&school[..], &[("year", day("2018"))]].concat(), &[]);
    add("certifications", &[("name", t("cert.name")), ("issuer", t("cert.issuer")), ("year", day("2021"))], &["cert.did1"]);
    for key in ["skill1", "skill2", "skill3"] {
        add("skills", &[("text", t(key))], &[]);
    }
    if let Some(f) = paper::fit(&doc) {
        (doc.look.size, doc.look.line, doc.look.gap) = (f.size, f.line, f.gap);
    }
    doc
}
