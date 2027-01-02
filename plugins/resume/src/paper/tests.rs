use super::flow::Item;
use super::looks::{self, TEMPLATES};
use super::*;
use crate::doc::{Doc, Entry};
use std::process::Command;
use std::sync::Once;

/// The fonts are not in the repository: `fonts.mjs` fetches them once into `target/fonts`.
pub fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let done = Command::new("node").arg("fonts.mjs").current_dir(here).status().is_ok_and(|s| s.success());
        assert!(done, "node fonts.mjs failed");
        init(here);
        font::look_in(here.join("../../target/fonts"));
    });
}

fn entry(id: i64, f: &[(&str, &str)], did: &[&str]) -> Entry {
    Entry { id, f: f.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), did: did.iter().map(|d| d.to_string()).collect(), ..Entry::default() }
}

fn put(doc: &mut Doc, kind: &str, e: Entry) {
    let s = doc.section_mut(kind).unwrap();
    s.shown = true;
    s.entries.push(e);
}

fn english() -> Doc {
    let mut d = Doc::new("Ana", 3, "en");
    d.contact.name = "Ana Reyes".into();
    d
}

/// The words of a page, line by line.
fn words(p: &Paper, page: usize) -> Vec<String> {
    let mut out: Vec<(f64, String)> = vec![];
    for i in &p.pages[page].items {
        let Item::Text { t, y, .. } = i else { continue };
        match out.last_mut().filter(|(at, _)| (at - y).abs() < 0.01) {
            Some((_, line)) => line.push_str(t),
            None => out.push((*y, t.clone())),
        }
    }
    out.into_iter().map(|(_, t)| t).collect()
}

const DID: &str = "Built the weekly report that three teams now read every Monday morning before they plan the week, with one page for each of the four regions";

fn long(jobs: usize) -> Doc {
    let mut d = english();
    d.section_mut("experience").unwrap().by_date = false;
    for n in 0..jobs {
        put(&mut d, "experience", entry(n as i64 + 1, &[("role", "Analyst"), ("company", &format!("Shop {n}")), ("start", "2019"), ("end", "2020"), ("place", "Lima")], &[DID; 5]));
    }
    d
}

#[test]
fn paper_has_the_size_and_the_margins_of_the_design() {
    ready();
    let mut d = english();
    let (l, a) = (lay(&d, 9), {
        d.look.paper = "a4".into();
        lay(&d, 9)
    });
    assert_eq!((l.w, l.h), (612.0, 792.0));
    assert!((a.w - 595.28).abs() < 0.01 && (a.h - 841.89).abs() < 0.01);
    assert!((l.top - 36.85).abs() < 0.01);
    let width = |p: &Paper| (p.w - 2.0 * 1.4 * 72.0 / 2.54) / 72.0 * 2.54;
    assert!((width(&l) - 18.79).abs() < 0.01 && (width(&a) - 18.2).abs() < 0.01);
}

#[test]
fn empty_fields_leave_no_marks_behind() {
    ready();
    for t in &TEMPLATES {
        for icons in [true, false] {
            let mut d = english();
            d.contact.city = "Lima".into();
            d.look.icons = icons;
            looks::apply(&mut d.look, t.key, "en");
            put(&mut d, "experience", entry(1, &[("company", "Shop")], &[]));
            put(&mut d, "projects", entry(2, &[("title", "Map"), ("start", "2020")], &["", "Drew it"]));
            put(&mut d, "education", entry(3, &[("degree", "BSc"), ("gpa", "3.9")], &[]));
            put(&mut d, "references", entry(4, &[("name", "Kim"), ("email", "kim@example.com")], &[]));
            put(&mut d, "awards", Entry { hidden: true, ..entry(5, &[("name", "Prize")], &[]) });
            for line in words(&lay(&d, 9), 0) {
                let bare = line.trim_matches([' ', ',', '|', '•', '-']);
                assert!(!bare.is_empty(), "{}: a line of marks alone: {line:?}", t.key);
                assert_eq!(line.trim_start_matches('•'), bare, "{}: {line:?}", t.key);
                assert!(!line.contains("AWARDS"), "{}: a section with nothing to show", t.key);
            }
        }
    }
}

#[test]
fn every_template_lays_out_three_pages_inside_the_margins() {
    ready();
    for t in &TEMPLATES {
        for size in ["letter", "a4"] {
            let mut d = long(12);
            d.look.paper = size.into();
            looks::apply(&mut d.look, t.key, "en");
            let p = lay(&d, 9);
            assert!(p.n >= 2, "{} {}", t.key, p.n);
            for (n, page) in p.pages.iter().enumerate() {
                assert!(page.used <= p.h - p.top + 0.02, "{} page {n}", t.key);
                for i in &page.items {
                    if let Item::Text { x, y, .. } = i {
                        assert!(*x >= 39.6 && *x < p.w - 39.6 && *y > p.top && *y < p.h - p.top, "{} page {n}: {i:?}", t.key);
                    }
                }
                let lines = words(&p, n);
                assert!(!lines.last().unwrap().contains("Shop"), "{}: an entry begins at the foot of page {n}", t.key);
                assert!(lines[0].contains("Analyst") || lines[0].contains("Shop") || lines[0].starts_with('•') || n == 0, "{}: page {n} begins with {:?}", t.key, lines[0]);
            }
        }
    }
}

#[test]
fn a_long_sentence_is_parted_with_two_lines_on_each_side() {
    ready();
    let mut d = english();
    let did = [DID; 9].join(" and ");
    assert!(count_lines(&d, &did) > 5);
    for n in 0..40 {
        put(&mut d, "projects", entry(n + 1, &[("title", "Map")], &[&did]));
    }
    let p = lay(&d, 9);
    for n in 1..p.pages.len() {
        let lines = words(&p, n);
        let rest = lines.iter().position(|l| l.starts_with("Map") || l.starts_with('•')).unwrap_or(lines.len());
        assert_ne!(rest, 1, "page {n} begins with one line left over");
    }
}

#[test]
fn ties_neighbours_of_one_company_only() {
    ready();
    let mut d = english();
    d.look.promo = true;
    d.section_mut("experience").unwrap().by_date = false;
    for (n, company) in ["Acme", " acme", "Beta", "Acme"].iter().enumerate() {
        put(&mut d, "experience", entry(n as i64 + 1, &[("role", &format!("Role {n}")), ("company", company)], &[]));
    }
    let lines = words(&lay(&d, 1), 0);
    assert_eq!(lines[2..], ["Acme", "Role 0", "Role 1", "Role 2", "Beta", "Role 3", "Acme"]);
}

#[test]
fn fills_a_page_as_the_design_counts_it() {
    // Body lines and sections on A4, in pages. The same sum the numbers of the design come from.
    let page = |lines: f64, sections: f64| move |f: f64, l: f64, g: f64| (lines * f * 0.85 * l + sections * (f * 1.15 * 1.35 + f * g + 6.0)) / 768.2;
    assert_eq!(fill(page(40.0, 5.0), false), Some(Fit { size: 11.0, line: 1.55, gap: 1.3, pages: 1 }));
    assert_eq!(fill(page(52.0, 5.0), false), Some(Fit { size: 9.0, line: 1.55, gap: 1.1, pages: 1 }));
    assert_eq!(fill(page(62.0, 5.0), true), Some(Fit { size: 11.0, line: 1.85, gap: 1.95, pages: 2 }));
    assert_eq!(fill(page(62.0, 5.0), false), None);
}

#[test]
fn names_the_characters_no_font_has() {
    ready();
    let mut d = english();
    d.contact.name = "Ana 😀 한도윤 渡邉 骨 Ñandú Ł".into();
    assert_eq!(lay(&d, 1).missing, ['😀']);
}

#[test]
fn breaks_korean_between_words_and_long_words_anywhere() {
    ready();
    let mut d = Doc::new("a", 1, "ko");
    d.contact.name = "한도윤".into();
    put(&mut d, "projects", entry(1, &[("title", "가")], &[&"재구매 고객 비율을 높여 매출 달성 ".repeat(6), &"가".repeat(200)]));
    let lines = words(&lay(&d, 1), 0);
    let ends: Vec<&String> = lines.iter().filter(|l| l.contains("고객")).collect();
    assert!(ends.len() > 1 && ends.iter().all(|l| ["재구매", "고객", "비율을", "높여", "매출", "달성"].iter().any(|w| l.ends_with(w))));
    assert!(lines.iter().filter(|l| l.contains("가가")).count() > 1);
}

#[test]
fn the_pdf_holds_the_words_in_reading_order() {
    ready();
    let mut d = Doc::new("지원서", 1, "ko");
    d.contact.name = "한도윤".into();
    looks::apply(&mut d.look, "columns", "ko");
    put(&mut d, "experience", entry(1, &[("role", "마케터"), ("company", "들꽃상점"), ("start", "2020-06"), ("end", "now")], &["<b>매출</b> 24억 원 <a href=\"https://example.com\">달성</a>"]));
    let text = pdf_extract::extract_text_from_mem(&pdf(&d, None).unwrap()).unwrap();
    let at = |w: &str| text.replace(char::is_whitespace, "").find(w).unwrap_or_else(|| panic!("{w} is not in {text}"));
    let places = ["한도윤", "경력", "마케터", "2020년6월-현재", "들꽃상점", "매출24억원달성"].map(at);
    assert!(places.is_sorted(), "{places:?}\n{text}");
}

#[test]
fn writes_a_word_file_for_every_template() {
    ready();
    for t in &TEMPLATES {
        let mut d = long(2);
        looks::apply(&mut d.look, t.key, "en");
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx(&d, None).unwrap())).unwrap();
        let xml = std::io::read_to_string(z.by_name("word/document.xml").unwrap()).unwrap();
        assert!(xml.contains("Ana") || xml.contains("ANA"));
        assert!(xml.contains("w:val=\"Heading1\"") && xml.contains("<w:numPr>") && !xml.contains("NaN"), "{}", t.key);
    }
}
