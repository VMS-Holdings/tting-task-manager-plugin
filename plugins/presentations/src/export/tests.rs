use super::*;
use crate::fonts;
use crate::model::*;
use crate::scene::tests::{pics, sample};
use plugin_kit::rpc::Fault;

fn deck(slides: Vec<Slide>, ratio: &str) -> Deck {
    Deck { title: "시험 & <자료>".into(), look: Look { theme: "peach".into(), lang: "ko".into(), ratio: ratio.into(), ..Look::default() }, slides, ..Deck::default() }
}

fn export(deck: &Deck, slides: &[usize], format: Format, done: &(dyn Fn(usize) -> bool + Sync)) -> Out<(Vec<u8>, &'static str)> {
    let folder = std::env::temp_dir();
    make(&Order { deck, slides, format, quality: 1, pics: &pics(), folder: &folder, done })
}

fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = ::zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..z.len()).map(|i| {
        let mut f = z.by_index(i).unwrap();
        let mut out = vec![];
        std::io::Read::read_to_end(&mut f, &mut out).unwrap();
        (f.name().to_string(), out)
    }).collect()
}

fn part(files: &[(String, Vec<u8>)], name: &str) -> String {
    let found = files.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
    String::from_utf8(found.1.clone()).unwrap()
}

#[test]
fn a_pdf_has_a_page_for_each_slide_and_letters_that_can_be_copied() {
    let mut slides: Vec<Slide> = ["cover", "body", "table", "chart"].iter().map(|l| sample(l, "ko")).collect();
    slides[1].push(Kind::Text { kind: "body".into(), runs: vec![Run { t: "site".into(), a: "https://example.com/a".into(), ..Run::default() }, Run { t: "bad".into(), a: "javascript:alert(1)".into(), ..Run::default() }] });
    let (bytes, end) = export(&deck(slides, "16:9"), &[0, 1, 2, 3], Format::Pdf, &|_| true).unwrap();
    assert_eq!(end, "pdf");
    let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap();
    assert_eq!(pages.len(), 4);
    let letters = |page: &str| page.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    assert!(letters(&pages[2]).contains("1,850") && letters(&pages[1]).contains("site"), "{}", pages[2]);
    // A computer without a Korean font, such as the one of the checks, has no letters to put in.
    if fonts::set(fonts::Face::Sans, "ko", 700).pick("중", None).is_some() {
        assert!(letters(&pages[0]).contains("중요할까요"), "{}", pages[0]);
    }
    let raw = String::from_utf8_lossy(&bytes);
    assert!(raw.contains("https://example.com/a") && !raw.contains("javascript"));
}

#[test]
fn a_powerpoint_file_is_whole() {
    let mut slides: Vec<Slide> = LAYOUTS.iter().map(|l| sample(l, "ko")).collect();
    slides[0].notes = "노트 <첫 줄>\n둘째 줄".into();
    slides[3].hidden = true;
    let all: Vec<usize> = (0..slides.len()).collect();
    let (bytes, end) = export(&deck(slides, "16:9"), &all, Format::Pptx, &|_| true).unwrap();
    assert_eq!(end, "pptx");
    let files = unzip(&bytes);
    let types = part(&files, "[Content_Types].xml");
    for (name, bytes) in &files {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let text = std::str::from_utf8(bytes).unwrap();
            usvg::roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(name.ends_with(".rels") || name == "[Content_Types].xml" || types.contains(&format!("\"/{name}\"")), "{name} has no type");
        }
        // Every relation leads to a part that is there.
        if let Some((folder, file)) = name.split_once("_rels/") {
            let text = std::str::from_utf8(bytes).unwrap();
            let _ = file;
            for r in usvg::roxmltree::Document::parse(text).unwrap().descendants().filter(|n| n.has_tag_name("Relationship") || n.tag_name().name() == "Relationship") {
                if r.attribute("TargetMode") == Some("External") {
                    continue;
                }
                let target = r.attribute("Target").unwrap();
                let whole = match target.strip_prefix("../") {
                    Some(rest) => format!("{}/{rest}", folder.trim_end_matches('/').rsplit_once('/').unwrap().0),
                    None => format!("{folder}{target}"),
                };
                assert!(files.iter().any(|(n, _)| *n == whole), "{name}: {whole}");
            }
        }
    }
    assert!(part(&files, "ppt/slides/slide4.xml").contains("show=\"0\"") && !part(&files, "ppt/slides/slide1.xml").contains("show=\"0\""));
    assert!(part(&files, "ppt/notesSlides/notesSlide1.xml").contains("노트 &lt;첫 줄&gt;"));
    assert!(!files.iter().any(|(n, _)| n == "ppt/notesSlides/notesSlide2.xml"));
    let table = LAYOUTS.iter().position(|l| *l == "table").unwrap() + 1;
    assert!(part(&files, &format!("ppt/slides/slide{table}.xml")).contains("<a:tbl>"));
}

#[test]
fn a_slide_that_grew_is_made_smaller_for_powerpoint() {
    let mut s = sample("body", "ko");
    s.push(Kind::Text { kind: "body".into(), runs: runs(&"길어지는 글 ".repeat(700)) });
    let d = deck(vec![s], "grow");
    let files = unzip(&export(&d, &[0], Format::Pptx, &|_| true).unwrap().0);
    let xml = part(&files, "ppt/slides/slide1.xml");
    let doc = usvg::roxmltree::Document::parse(&xml).unwrap();
    for x in doc.descendants().filter(|n| n.tag_name().name() == "xfrm") {
        let get = |name: &str, key: &str| x.children().find(|c| c.tag_name().name() == name).and_then(|c| c.attribute(key)).and_then(|v| v.parse::<i64>().ok()).unwrap();
        assert!(get("off", "y") + get("ext", "cy") <= 6_858_000 && get("off", "x") + get("ext", "cx") <= 12_192_000);
    }
}

#[test]
fn pictures_of_one_or_many_slides() {
    let d = deck(vec![sample("cover", "ko"), sample("text_pic", "ko")], "4:3");
    let (one, end) = export(&d, &[1], Format::Png, &|_| true).unwrap();
    let size = image::load_from_memory(&one).unwrap();
    assert_eq!((end, size.width(), size.height()), ("png", 1280, 960));
    let (many, end) = export(&d, &[0, 1], Format::Png, &|_| true).unwrap();
    assert_eq!((end, unzip(&many).into_iter().map(|(n, _)| n).collect::<Vec<_>>()), ("zip", vec!["01.png".to_string(), "02.png".to_string()]));
}

#[test]
fn it_tells_how_far_it_is_and_stops() {
    let d = deck((0..12).map(|_| sample("body", "ko")).collect(), "16:9");
    let all: Vec<usize> = (0..12).collect();
    for format in [Format::Pdf, Format::Pptx, Format::Png] {
        let told = Mutex::new(vec![]);
        export(&d, &all, format, &|n| { lock(&told).push(n); true }).unwrap();
        assert_eq!(*lock(&told), (1..=12).collect::<Vec<_>>());
        assert!(matches!(export(&d, &all, format, &|n| n < 3), Err(Fault(_, e)) if e == "error.stopped"));
    }
    assert!(export(&d, &[], Format::Pdf, &|_| true).is_err() && export(&d, &[99], Format::Pdf, &|_| true).is_err());
}

/// The text of a slide of PowerPoint as it is read there: its own breaks, and the numbers it counts by itself.
fn read_slide(xml: &str) -> String {
    let doc = usvg::roxmltree::Document::parse(xml).unwrap();
    let mut out = String::new();
    for body in doc.descendants().filter(|n| n.tag_name().name() == "txBody") {
        let mut counts = [0_usize; 9];
        for p in body.children().filter(|n| n.tag_name().name() == "p") {
            let look = p.children().find(|n| n.tag_name().name() == "pPr");
            if look.is_some_and(|l| l.children().any(|n| n.tag_name().name() == "buAutoNum")) {
                let level: usize = look.and_then(|l| l.attribute("lvl")).and_then(|v| v.parse().ok()).unwrap();
                counts[level] += 1;
                counts[level + 1..].fill(0);
                out += &format!("{}.", counts[level]);
            }
            for n in p.children() {
                match n.tag_name().name() {
                    "br" => out.push('\n'),
                    "r" => out += n.children().find(|t| t.tag_name().name() == "t").and_then(|t| t.text()).unwrap_or(""),
                    _ => {}
                }
            }
            out.push('\n');
        }
    }
    out
}

#[test]
fn line_breaks_and_numbers_are_the_same_in_every_file() {
    let line = |t: &str, lv| ListItem { runs: runs(t), lv, done: false };
    let mut s = Slide::default();
    s.push(Kind::List { style: "num".into(), items: vec![line("AA\nBB", 0), line("", 0), line("CC", 0), line("DD", 1), line("", 1), line("EE", 1), line("", 0), line("FF", 1), line("GG", 0), line("HH", 1)] });
    s.push(Kind::Table { head: true, rows: vec![vec!["II\nJJ".into(), "KK".into()], vec!["LL\n\nMM".into(), "NN".into()]] });
    s.push(Kind::Text { kind: "body".into(), runs: runs("OO\nPP") });
    s.push(Kind::Quote { runs: runs("QQ\nRR"), by: runs("SS") });
    let d = deck(vec![s], "16:9");
    let want = ["1.AA", "BB", "2.CC", "1.DD", "2.EE", "3.FF", "3.GG", "1.HH", "II", "JJ", "KK", "LL", "MM", "NN", "OO", "PP", "QQ", "RR", "SS"];
    let tidy = |text: &str| text.lines().map(|l| l.chars().filter(|c| !c.is_whitespace()).collect::<String>()).filter(|l| !l.is_empty()).collect::<Vec<_>>();

    let files = unzip(&export(&d, &[0], Format::Pptx, &|_| true).unwrap().0);
    assert_eq!(tidy(&read_slide(&part(&files, "ppt/slides/slide1.xml"))), want);

    // The PNG and the PDF are both made of this SVG: a line is a `text`, a number stands before it.
    let svg = scenes(&Order { deck: &d, slides: &[0], format: Format::Png, quality: 1, pics: &pics(), folder: Path::new(""), done: &|_| true })[0].svg();
    let doc = usvg::roxmltree::Document::parse(&svg).unwrap();
    let mut lines: Vec<String> = vec![];
    for t in doc.descendants().filter(|n| n.tag_name().name() == "text") {
        let text: String = t.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
        match lines.last_mut().filter(|l| l.ends_with('.')) {
            Some(number) => number.push_str(&text),
            None => lines.push(text),
        }
    }
    assert_eq!(tidy(&lines.join("\n")), want);
    let pdf = pdf_extract::extract_text_from_mem(&export(&d, &[0], Format::Pdf, &|_| true).unwrap().0).unwrap();
    let pdf: String = pdf.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(want.iter().all(|w| pdf.contains(w)) && !pdf.contains("4."), "{pdf}");
}
