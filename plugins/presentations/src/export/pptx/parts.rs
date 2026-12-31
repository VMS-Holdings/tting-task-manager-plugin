//! The parts of a PowerPoint file that hold no slide: what the format asks for around them.
use super::{Sheet, tag};
use crate::export::Order;
use crate::fonts::{self, Face};
use crate::paint::escape;
use crate::themes;
use std::fmt::Write;

pub const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
"#;
pub const NAMES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
pub const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAP: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

/// The relations of a part: the kind, the target and whether it is outside of the file.
pub fn rels(all: &[(&'static str, String, bool)]) -> String {
    let mut out = format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (i, (kind, target, outside)) in all.iter().enumerate() {
        let mode = if *outside { r#" TargetMode="External""# } else { "" };
        let _ = write!(out, r#"<Relationship Id="rId{}" Type="{OFFICE}/{kind}" Target="{}"{mode}/>"#, i + 1, escape(target));
    }
    out.push_str("</Relationships>");
    out
}

pub fn notes_rels(n: usize) -> String {
    rels(&[("notesMaster", "../notesMasters/notesMaster1.xml".into(), false), ("slide", format!("../slides/slide{n}.xml"), false)])
}

fn holder(id: usize, name: &str, kind: &str, at: [i64; 4], text: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>{text}</p:sp>"#,
        at[0], at[1], at[2], at[3]
    )
}

fn body(text: &str, lang: &str) -> String {
    let mut out = String::from("<p:txBody><a:bodyPr/><a:lstStyle/>");
    for line in text.split('\n') {
        let line = escape(line.trim_end_matches('\r'));
        let _ = if line.is_empty() { write!(out, r#"<a:p><a:endParaRPr lang="{lang}"/></a:p>"#) } else { write!(out, r#"<a:p><a:r><a:rPr lang="{lang}" dirty="0"/><a:t>{line}</a:t></a:r></a:p>"#) };
    }
    out.push_str("</p:txBody>");
    out
}

const PICTURE_AT: [i64; 4] = [685_800, 1_143_000, 5_486_400, 3_086_100];
const NOTES_AT: [i64; 4] = [685_800, 4_400_550, 5_486_400, 3_600_450];

fn slide_image(id: usize) -> String {
    let [x, y, w, h] = PICTURE_AT;
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Slide Image {id}"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:sp>"#
    )
}

pub fn notes(text: &str, lang: &str) -> String {
    let held = holder(3, "Notes 3", r#"type="body" idx="1""#, NOTES_AT, &body(text, lang));
    format!(r#"{HEAD}<p:notes {NAMES}><p:cSld><p:spTree>{TREE}{}{held}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#, slide_image(2))
}

fn theme(order: &Order) -> String {
    let look = &order.deck.look;
    let t = themes::theme(&look.theme);
    let one = |name: &str, c: &str| format!(r#"<a:{name}><a:srgbClr val="{}"/></a:{name}>"#, c.trim_start_matches('#'));
    let colors: String = [("dk1", t.ink), ("lt1", t.paper), ("dk2", t.pale), ("lt2", t.desk), ("accent1", t.accent), ("accent2", t.second), ("accent3", t.third), ("accent4", t.pale), ("accent5", t.ink), ("accent6", t.desk), ("hlink", t.accent), ("folHlink", t.accent)]
        .iter().map(|(n, c)| one(n, c)).collect();
    let font = |tag: &str, face: Face| {
        let [latin, east, thai] = fonts::set(face, &look.lang, 400).office();
        format!(r#"<a:{tag}><a:latin typeface="{}"/><a:ea typeface="{}"/><a:cs typeface="{}"/></a:{tag}>"#, escape(&latin), escape(&east), escape(&thai))
    };
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let line = |w: u32| format!(r#"<a:ln w="{w}" cap="flat" cmpd="sng" algn="ctr">{fill}<a:prstDash val="solid"/></a:ln>"#);
    let plain = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        r#"{HEAD}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{0}"><a:themeElements><a:clrScheme name="{0}">{colors}</a:clrScheme><a:fontScheme name="{0}">{1}{2}</a:fontScheme><a:fmtScheme name="{0}"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{3}{4}{5}</a:lnStyleLst><a:effectStyleLst>{plain}{plain}{plain}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#,
        t.id, font("majorFont", Face::of(t.face)), font("minorFont", Face::Sans), line(6350), line(12_700), line(19_050)
    )
}

/// Every part but the slides, their notes and the pictures.
pub fn frame(order: &Order, sheets: &[Sheet], wide: f32) -> Vec<(String, Vec<u8>)> {
    let lang = tag(&order.deck.look.lang);
    let (w, h) = ((wide * super::UNIT) as i64, 6_858_000_i64);
    let edge = 685_800;
    let title = |text: &str| holder(2, "Title 2", r#"type="title""#, [edge, 609_600, w - edge * 2, 685_800], &body(text, lang));
    let held = title("") + &holder(3, "Text 3", r#"type="body" idx="1""#, [edge, 1_600_000, w - edge * 2, 4_600_000], &body("", lang));
    let level = |n: usize, size: u32, font: &str| {
        format!(r#"<a:lvl{n}pPr marL="0" indent="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:buNone/><a:defRPr sz="{size}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+{font}-lt"/><a:ea typeface="+{font}-ea"/><a:cs typeface="+{font}-cs"/></a:defRPr></a:lvl{n}pPr>"#)
    };
    let levels = |size: u32| (1..=9).map(|n| level(n, size, "mn")).collect::<String>();
    let master = format!(
        r#"{HEAD}<p:sldMaster {NAMES}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{TREE}{held}</p:spTree></p:cSld>{MAP}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle>{}</p:titleStyle><p:bodyStyle>{}</p:bodyStyle><p:otherStyle>{}</p:otherStyle></p:txStyles></p:sldMaster>"#,
        level(1, 3450, "mj"), levels(1575), levels(1575)
    );
    let layout = format!(r#"{HEAD}<p:sldLayout {NAMES} type="titleOnly" preserve="1"><p:cSld name="Title Only"><p:spTree>{TREE}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#, title(""));
    let notes_master = format!(
        r#"{HEAD}<p:notesMaster {NAMES}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{TREE}{}{}</p:spTree></p:cSld>{MAP}<p:notesStyle>{}</p:notesStyle></p:notesMaster>"#,
        slide_image(2), holder(3, "Notes 3", r#"type="body" sz="quarter" idx="1""#, NOTES_AT, &body("", lang)), (1..=9).map(|n| level(n, 1200, "mn").replace(r#"<a:schemeClr val="tx1"/>"#, r#"<a:srgbClr val="111111"/>"#)).collect::<String>()
    );

    let n = sheets.len();
    let mut links: Vec<(&'static str, String, bool)> = vec![
        ("slideMaster", "slideMasters/slideMaster1.xml".into(), false), ("notesMaster", "notesMasters/notesMaster1.xml".into(), false), ("theme", "theme/theme1.xml".into(), false),
        ("presProps", "presProps.xml".into(), false), ("viewProps", "viewProps.xml".into(), false), ("tableStyles", "tableStyles.xml".into(), false),
    ];
    let before = links.len();
    links.extend((1..=n).map(|i| ("slide", format!("slides/slide{i}.xml"), false)));
    let ids: String = (0..n).map(|i| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + i, before + i + 1)).collect();
    let kind = if wide < 1000.0 { r#" type="screen4x3""# } else { "" };
    let presentation = format!(
        r#"{HEAD}<p:presentation {NAMES} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId2"/></p:notesMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{w}" cy="{h}"{kind}/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle>{}</p:defaultTextStyle></p:presentation>"#,
        levels(1575)
    );

    let mut types = format!(r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>"#);
    let mut say = |name: &str, kind: &str| {
        let _ = write!(types, r#"<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-{kind}+xml"/>"#);
    };
    let show = "officedocument.presentationml";
    say("ppt/presentation.xml", &format!("{show}.presentation.main"));
    say("ppt/slideMasters/slideMaster1.xml", &format!("{show}.slideMaster"));
    say("ppt/slideLayouts/slideLayout1.xml", &format!("{show}.slideLayout"));
    say("ppt/notesMasters/notesMaster1.xml", &format!("{show}.notesMaster"));
    say("ppt/presProps.xml", &format!("{show}.presProps"));
    say("ppt/viewProps.xml", &format!("{show}.viewProps"));
    say("ppt/tableStyles.xml", &format!("{show}.tableStyles"));
    say("ppt/theme/theme1.xml", "officedocument.theme");
    say("ppt/theme/theme2.xml", "officedocument.theme");
    say("docProps/core.xml", "package.core-properties");
    say("docProps/app.xml", "officedocument.extended-properties");
    for (i, sheet) in sheets.iter().enumerate() {
        say(&format!("ppt/slides/slide{}.xml", i + 1), &format!("{show}.slide"));
        if sheet.notes.is_some() {
            say(&format!("ppt/notesSlides/notesSlide{}.xml", i + 1), &format!("{show}.notesSlide"));
        }
    }
    types.push_str("</Types>");

    let root = format!(
        r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="{OFFICE}/extended-properties" Target="docProps/app.xml"/></Relationships>"#
    );
    let core = format!(
        r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:language>{lang}</dc:language></cp:coreProperties>"#,
        escape(&order.deck.title)
    );
    let app = format!(r#"{HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Slides>{n}</Slides></Properties>"#);
    let theme = theme(order);
    let all: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", types),
        ("_rels/.rels", root),
        ("docProps/core.xml", core),
        ("docProps/app.xml", app),
        ("ppt/presentation.xml", presentation),
        ("ppt/_rels/presentation.xml.rels", rels(&links)),
        ("ppt/presProps.xml", format!("{HEAD}<p:presentationPr {NAMES}/>")),
        ("ppt/viewProps.xml", format!("{HEAD}<p:viewPr {NAMES}/>")),
        ("ppt/tableStyles.xml", format!(r#"{HEAD}<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"/>"#)),
        ("ppt/theme/theme2.xml", theme.clone()),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into(), false), ("theme", "../theme/theme1.xml".into(), false)])),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("slideMaster", "../slideMasters/slideMaster1.xml".into(), false)])),
        ("ppt/notesMasters/notesMaster1.xml", notes_master),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels(&[("theme", "../theme/theme2.xml".into(), false)])),
    ];
    all.into_iter().map(|(name, text)| (name.to_string(), text.into_bytes())).collect()
}
