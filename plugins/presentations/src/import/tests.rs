use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

fn pack(files: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in files {
        z.start_file(*name, SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn take(bytes: &[u8]) -> Out<Taken> {
    read("", bytes, &|| false)
}
fn text(bytes: &[u8]) -> String {
    take(bytes).unwrap().text
}
fn why(bytes: &[u8]) -> String {
    take(bytes).unwrap_err().1
}

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn pptx(slides: &[&str]) -> Vec<u8> {
    let ids: String = (1..=slides.len()).rev().map(|n| format!("<p:sldId id=\"{}\" r:id=\"r{n}\"/>", 255 + n)).collect();
    let deck = format!("<p:presentation xmlns:p=\"p\" xmlns:r=\"{REL}\"><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>");
    let rels: String = (1..=slides.len()).map(|n| format!("<Relationship Id=\"r{n}\" Type=\"slide\" Target=\"slides/slide{n}.xml\"/>")).collect();
    let mut files = vec![
        ("[Content_Types].xml".to_string(), "<Types/>".to_string()),
        ("_rels/.rels".into(), "<Relationships><Relationship Id=\"a\" Type=\"x/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>".into()),
        ("ppt/presentation.xml".into(), deck),
        ("ppt/_rels/presentation.xml.rels".into(), format!("<Relationships>{rels}</Relationships>")),
    ];
    for (i, s) in slides.iter().enumerate() {
        files.push((format!("ppt/slides/slide{}.xml", i + 1), format!("<p:sld xmlns:p=\"p\" xmlns:a=\"a\" show=\"0\"><p:cSld><p:spTree>{s}</p:spTree></p:cSld></p:sld>")));
    }
    pack(&files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>())
}
fn shape(kind: &str, paragraphs: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:nvPr>{kind}</p:nvPr></p:nvSpPr><p:txBody>{paragraphs}</p:txBody></p:sp>")
}

fn docx(body: &str) -> Vec<u8> {
    let styles = "<w:styles xmlns:w=\"w\"><w:style w:styleId=\"T\"><w:name w:val=\"Title\"/></w:style><w:style w:styleId=\"1\"><w:name w:val=\"heading 1\"/></w:style><w:style w:styleId=\"2\"><w:name w:val=\"heading 2\"/></w:style>
        <w:style w:styleId=\"mine\"><w:name w:val=\"My head\"/><w:basedOn w:val=\"2\"/></w:style><w:style w:styleId=\"LB\"><w:name w:val=\"List Bullet\"/><w:pPr><w:numPr><w:numId w:val=\"1\"/></w:numPr></w:pPr></w:style></w:styles>";
    let lists = "<w:numbering xmlns:w=\"w\"><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"bullet\"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId=\"1\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/></w:lvl>
        <w:lvl w:ilvl=\"1\"><w:numFmt w:val=\"bullet\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>";
    let body = format!("<w:document xmlns:w=\"w\" xmlns:mc=\"mc\"><w:body>{body}</w:body></w:document>");
    pack(&[("[Content_Types].xml", "<Types/>"), ("word/document.xml", &body), ("word/styles.xml", styles), ("word/numbering.xml", lists)])
}
fn p(look: &str, words: &str) -> String {
    format!("<w:p><w:pPr>{look}</w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>")
}

#[test]
fn slides_come_in_the_order_of_the_deck_with_levels_and_tables() {
    let first = [
        shape("<p:ph type=\"body\"/>", "<a:p><a:r><a:t>큰 점</a:t></a:r></a:p><a:p><a:pPr lvl=\"1\"/><a:r><a:t>작은 </a:t></a:r><a:r><a:t>점</a:t></a:r></a:p><a:p><a:pPr><a:buNone/></a:pPr><a:r><a:t>그냥 글</a:t></a:r></a:p>"),
        shape("<p:ph type=\"title\"/>", "<a:p><a:r><a:t>첫</a:t></a:r><a:br/><a:r><a:t>제목</a:t></a:r></a:p>"),
        shape("<p:ph type=\"sldNum\"/>", "<a:p><a:fld><a:t>7</a:t></a:fld></a:p>"),
    ];
    let second = "<p:grpSp>".to_string()
        + &shape("", "<a:p><a:pPr><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:t>하나</a:t></a:r></a:p><a:p><a:pPr><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:t>둘</a:t></a:r></a:p>")
        + "</p:grpSp><p:graphicFrame><a:tbl><a:tr><a:tc><p:txBody><a:p><a:r><a:t>달</a:t></a:r></a:p></p:txBody></a:tc><a:tc><p:txBody><a:p><a:r><a:t>a|b</a:t></a:r></a:p></p:txBody></a:tc></a:tr></a:tbl></p:graphicFrame>";
    assert_eq!(text(&pptx(&[&second, &first.concat()])), "# 첫 제목\n\n- 큰 점\n  - 작은 점\n그냥 글\n\n---\n\n1. 하나\n2. 둘\n\n| 달 | a｜b |");
}

#[test]
fn a_document_keeps_heads_lists_and_tables() {
    let cell = |look: &str, t: &str| format!("<w:tc><w:tcPr>{look}</w:tcPr>{}</w:tc>", p("", t));
    let body = [
        p("<w:pStyle w:val=\"T\"/>", "보고서"),
        p("<w:pStyle w:val=\"1\"/>", "A &amp; B"),
        p("<w:pStyle w:val=\"mine\"/>", "작은 제목"),
        p("", "본문"),
        p("<w:pStyle w:val=\"LB\"/>", "점"),
        p("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr>", "하나"),
        p("<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"2\"/></w:numPr>", "안쪽"),
        p("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr>", "둘"),
        format!("<w:tbl><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>", cell("<w:vMerge w:val=\"restart\"/>", "가"), cell("", "나"), cell("<w:vMerge/>", ""), cell("", "다")),
        "<w:p><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:ins><w:r><w:t>남음</w:t></w:r></w:ins><mc:Fallback><w:r><w:t>again</w:t></w:r></mc:Fallback></w:p>".into(),
    ];
    assert_eq!(text(&docx(&body.concat())), "# 보고서\n\n# A & B\n\n## 작은 제목\n\n본문\n- 점\n1. 하나\n  - 안쪽\n2. 둘\n\n| 가 | 나 |\n|  | 다 |\n\n남음");
}

#[test]
fn plain_text_in_any_of_the_usual_encodings() {
    let words = "발표 자료\n---\n둘째 장";
    let wide = |f: fn(u16) -> [u8; 2], bom: [u8; 2]| bom.into_iter().chain(words.encode_utf16().flat_map(f)).collect::<Vec<_>>();
    assert_eq!(text(words.as_bytes()), words);
    assert_eq!(text(&["\u{feff}", words].concat().into_bytes()), words);
    assert_eq!(text(&wide(u16::to_le_bytes, [0xFF, 0xFE])), words);
    assert_eq!(text(&wide(u16::to_be_bytes, [0xFE, 0xFF])), words);
    assert_eq!(text(&encoding_rs::EUC_KR.encode(words).0), words);
    assert_eq!(text(b"a\r\n\r\n\r\n\r\nb  \r\n"), "a\n\nb");
}

#[test]
fn says_why_a_file_cannot_be_read() {
    assert_eq!(why(b""), "error.file_empty");
    assert_eq!(why(b" \n "), "error.file_empty");
    assert_eq!(why(b"\x89PNG\r\n\x1a\n\0\0"), "error.file_type");
    assert_eq!(why(b"{\\rtf1 hello}"), "error.file_type");
    assert_eq!(why(b"%PDF-1.7 nothing"), "error.file_broken");
    assert_eq!(why(b"PK\x03\x04 nothing"), "error.file_broken");
    assert_eq!(why(&pack(&[("[Content_Types].xml", ""), ("xl/workbook.xml", "x")])), "error.file_type");
    assert_eq!(why(&pack(&[("a.txt", "x")])), "error.file_type");
    assert_eq!(why(&docx("")), "error.file_empty");
    assert_eq!(why(&docx("<w:p>")), "error.file_broken");
    assert_eq!(why(&vec![b'a'; FILE_MAX + 1]), "error.file_size");
    let old = |name: &str| [0xD0, 0xCF, 0x11, 0xE0, 0, 0].into_iter().chain(name.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
    assert_eq!(why(&old("EncryptedPackage")), "error.file_locked");
    assert_eq!(why(&old("WordDocument")), "error.file_old");
    assert_eq!(why(&old("PowerPoint Document")), "error.file_old");
    assert_eq!(why(&old("Workbook")), "error.file_type");
}

#[test]
fn a_file_that_unpacks_without_end_is_refused() {
    let zeros = " ".repeat(office::XML_MAX as usize + 10);
    assert_eq!(why(&docx(&zeros)), "error.file_size");
    let mut z = flate2::write::ZlibEncoder::new(b"%PDF-1.7\n1 0 obj <</Length 1>> stream\n".to_vec(), flate2::Compression::best());
    z.write_all(&vec![0; 70 * 1024 * 1024]).unwrap();
    assert_eq!(why(&z.finish().unwrap()), "error.file_size");
}

#[test]
fn very_deep_files_do_not_end_the_program() {
    let deep = format!("{}{}{}", "<w:sdt>".repeat(100_000), p("", "x"), "</w:sdt>".repeat(100_000));
    let _ = take(&docx(&deep));
}

#[test]
fn a_reader_that_panics_or_never_ends_is_left_behind() {
    const LOST: &str = "error.file_broken";
    let long = Duration::from_secs(5);
    let endless = |quit: &AtomicBool| {
        while !quit.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(Taken::default())
    };
    assert_eq!(within(long, LOST, &|| false, |_| panic!("on purpose")).unwrap_err().1, "error.file_broken");
    assert_eq!(within(Duration::from_millis(150), LOST, &|| false, endless).unwrap_err().1, "error.file_broken");
    let began = Instant::now();
    assert_eq!(within(long, LOST, &|| true, endless).unwrap(), Taken::default());
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_long_text_keeps_its_beginning() {
    let long = "가나다라마바사아자\n".repeat(12_000);
    let t = take(long.as_bytes()).unwrap();
    assert_eq!(t.cut_from, Some(119_999));
    assert!(t.text.chars().count() <= TEXT_MAX && t.text.chars().count() > TEXT_MAX - 20 && t.text.ends_with('자'));
    assert_eq!(cut("a".repeat(TEXT_MAX)).cut_from, None);
}

fn line(x: f64, end: f64, y: f64, text: &str) -> pdf::Line {
    pdf::Line { x, end, y, size: 10.0, text: text.into() }
}

#[test]
fn lines_of_a_page_become_paragraphs() {
    let page = vec![
        line(50.0, 400.0, 700.0, "우리는 이번 분기에 새로운 서비스를 시작했고 고객의 "),
        line(50.0, 395.0, 685.0, "의견을 모았다. 그 결과 많은 사람이 빠른 답을 원한다는 것을 알"),
        line(50.0, 120.0, 670.0, "게 되었다. "),
        line(50.0, 200.0, 655.0, "다음 문단이다. "),
        line(60.0, 200.0, 630.0, "• 첫째"),
        line(80.0, 200.0, 615.0, "◦ 안쪽"),
        line(60.0, 200.0, 600.0, "• 둘째"),
        line(300.0, 305.0, 30.0, "1"),
    ];
    let two = vec![line(50.0, 400.0, 700.0, "This is the sentence that goes to the end of the infor-"), line(50.0, 390.0, 685.0, "mation and beyond it to where the next line starts"), line(50.0, 90.0, 670.0, "again.")];
    let want = "우리는 이번 분기에 새로운 서비스를 시작했고 고객의 의견을 모았다. 그 결과 많은 사람이 빠른 답을 원한다는 것을 알게 되었다.\n다음 문단이다.\n- 첫째\n  - 안쪽\n- 둘째\n\n---\n\nThis is the sentence that goes to the end of the information and beyond it to where the next line starts again.";
    assert_eq!(tidy(&pdf::join(vec![page, two])), want);
}

fn pdf(pages: &[&str]) -> Vec<u8> {
    use pdf_extract::{Dictionary, Document, Object, Stream};
    let dict = |all: Vec<(&str, Object)>| all.into_iter().map(|(k, v)| (k.as_bytes().to_vec(), v)).collect::<Dictionary>();
    let name = |n: &str| Object::Name(n.into());
    let mut doc = Document::with_version("1.5");
    let tree = doc.new_object_id();
    let font = doc.add_object(dict(vec![("Type", name("Font")), ("Subtype", name("Type1")), ("BaseFont", name("Helvetica"))]));
    let kids: Vec<Object> = pages
        .iter()
        .map(|p| {
            let words = doc.add_object(Stream::new(Dictionary::new(), p.as_bytes().to_vec()));
            let room = dict(vec![("Font", dict(vec![("F1", font.into())]).into())]);
            let size: Vec<Object> = [0, 0, 600, 800].map(|n: i64| n.into()).to_vec();
            doc.add_object(dict(vec![("Type", name("Page")), ("Parent", tree.into()), ("Contents", words.into()), ("Resources", room.into()), ("MediaBox", size.into())])).into()
        })
        .collect();
    let count = kids.len() as i64;
    doc.objects.insert(tree, dict(vec![("Type", name("Pages")), ("Kids", kids.into()), ("Count", count.into())]).into());
    let root = doc.add_object(dict(vec![("Type", name("Catalog")), ("Pages", tree.into())]));
    doc.trailer.set("Root", root);
    let mut out = vec![];
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn pages_of_a_pdf_are_parted_and_say_what_is_meant() {
    let first = "BT /F1 12 Tf 50 700 Td (Hello there, ) Tj /Span <</ActualText <FEFFAC00B098>>> BDC (xx) Tj EMC ( again) Tj ET BT /F1 12 Tf 300 20 Td (1) Tj ET";
    assert_eq!(text(&pdf(&[first, "BT /F1 12 Tf 50 700 Td (Second page) Tj ET"])), "Hello there, 가나 again\n\n---\n\nSecond page");
    assert_eq!(why(&pdf(&["0 0 100 100 re f"])), "error.file_scan");
}
