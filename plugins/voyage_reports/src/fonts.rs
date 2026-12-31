//! The computer's own fonts: which one has a letter, and how wide text is.
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use plugin_kit::rpc::lock;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use ttf_parser::{Face, name_id};

#[cfg(target_os = "macos")]
const FOLDERS: [&str; 3] = ["/System/Library/Fonts", "/Library/Fonts", DOWNLOADED];
#[cfg(target_os = "windows")]
const FOLDERS: [&str; 1] = ["C:\\Windows\\Fonts"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FOLDERS: [&str; 2] = ["/usr/share/fonts", "/usr/local/share/fonts"];

/// Where macOS keeps everything it downloads later; only its font folders are looked into.
const DOWNLOADED: &str = "/System/Library/AssetsV2";

const LATIN: &[&str] = &[
    "Helvetica Neue",
    "Segoe UI",
    "Inter",
    "Noto Sans",
    "Open Sans",
    "Roboto",
    "Ubuntu",
    "Cantarell",
    "Liberation Sans",
    "DejaVu Sans",
    "Arial",
];
const KO: &[&str] = &[
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Noto Sans CJK KR",
    "Noto Sans KR",
    "NanumGothic",
    "NanumBarunGothic",
    "UnDotum",
];
const JA: &[&str] = &[
    "Hiragino Sans",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "IPAexGothic",
    "IPAGothic",
    "TakaoGothic",
    "VL Gothic",
];
const ZH: &[&str] = &[
    "PingFang SC",
    "Hiragino Sans GB",
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
    "Droid Sans Fallback",
];
const SIGNS: &[&str] = &[
    "Arial Unicode MS",
    "Apple Symbols",
    "Segoe UI Symbol",
    "Noto Sans Symbols2",
    "Apple Color Emoji",
    "Segoe UI Emoji",
    "Noto Color Emoji",
];

struct Entry {
    data: &'static [u8],
    index: u32,
    family: String,
    weight: u16,
    /// A font that holds every weight between these two.
    range: Option<(f32, f32)>,
}

pub struct Loaded {
    pub font: Font,
    face: Face<'static>,
}

/// Every upright font of the computer. Files are mapped, not read, and stay mapped while the process runs.
static INDEX: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut folders: Vec<PathBuf> = FOLDERS.iter().map(PathBuf::from).collect();
    while let Some(dir) = folders.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link may lead back up; only real folders are walked, while a linked file is still a font.
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if !entry.path().starts_with(DOWNLOADED)
                    || entry.path().to_string_lossy().contains("Font")
                {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|e| {
                ["ttf", "ttc", "otf", "otc"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            }) {
                add(&path, &mut out);
            }
        }
    }
    // The same order on every run, whatever order the folder gives.
    out.sort_by(|a, b| (&a.family, a.weight, a.index).cmp(&(&b.family, b.weight, b.index)));
    out
});

fn add(path: &std::path::Path, out: &mut Vec<Entry>) {
    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    // SAFETY: a system font is replaced as a whole file by the system, never written in place.
    let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else {
        return;
    };
    let data: &'static [u8] = Box::leak(Box::new(map));
    for index in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1) {
        let Ok(face) = Face::parse(data, index) else {
            continue;
        };
        if face.is_italic()
            || face.is_oblique()
            || face.width() != ttf_parser::Width::Normal
            || !face.is_outline_embedding_allowed()
        {
            continue;
        }
        // Old Mac names are not Unicode; the English ones are plain ASCII.
        let read = |n: ttf_parser::name::Name| {
            n.to_string()
                .or_else(|| String::from_utf8(n.name.to_vec()).ok())
                .filter(|s| s.is_ascii())
        };
        let name = |id| {
            face.names()
                .into_iter()
                .filter(|n| n.name_id == id)
                .find_map(read)
        };
        let Some(family) = name(name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(name_id::FAMILY))
        else {
            continue;
        };
        let range = face
            .variation_axes()
            .into_iter()
            .find(|a| a.tag == WEIGHT)
            .map(|a| (a.min_value, a.max_value));
        out.push(Entry {
            data,
            index,
            family,
            weight: face.weight().to_number(),
            range,
        });
    }
}

const WEIGHT: ttf_parser::Tag = ttf_parser::Tag::from_bytes(b"wght");

fn families(lang: &str, c: char) -> impl Iterator<Item = &'static str> {
    let order: [&[&str]; 4] = match lang {
        // The digits of the Korean and Chinese fonts of macOS have different widths, so numbers under each other would not line up.
        "ko" if c.is_ascii() => [LATIN, KO, JA, ZH],
        "zh-Hans" if c.is_ascii() => [LATIN, ZH, JA, KO],
        "ko" => [KO, LATIN, JA, ZH],
        "ja" => [JA, LATIN, KO, ZH],
        "zh-Hans" => [ZH, LATIN, JA, KO],
        _ => [LATIN, KO, JA, ZH],
    };
    order.into_iter().chain([SIGNS]).flatten().copied()
}

/// The nearest weight the way a browser picks it: a light text looks for lighter ones first, a bold text for bolder ones.
fn distance(have: u16, want: u16) -> u16 {
    let wrong_way = if want < 400 {
        have > want
    } else if want > 500 {
        have < want
    } else {
        have < want || have > 500
    };
    have.abs_diff(want) + if wrong_way { 1000 } else { 0 }
}

fn load(entry: &Entry, weight: u16) -> Option<&'static Loaded> {
    type Key = (usize, u32, u16);
    static LOADED: LazyLock<Mutex<HashMap<Key, Option<&'static Loaded>>>> =
        LazyLock::new(Mutex::default);
    let key = (
        entry.data.as_ptr() as usize,
        entry.index,
        if entry.range.is_some() { weight } else { 0 },
    );
    *lock(&LOADED).entry(key).or_insert_with(|| {
        let mut face = Face::parse(entry.data, entry.index).ok()?;
        let mut axes = vec![];
        if let Some((min, max)) = entry.range {
            let at = f32::from(weight).clamp(min, max);
            face.set_variation(WEIGHT, at)?;
            axes.push((Tag::new(b"wght"), at));
        }
        let font = Font::new_variable(entry.data.into(), entry.index, &axes)?;
        Some(Box::leak(Box::new(Loaded { font, face })))
    })
}

fn find(lang: &str, weight: u16, c: char) -> Option<(&'static Loaded, u16)> {
    let has = |l: &'static Loaded| l.face.glyph_index(c).filter(|g| g.0 != 0).map(|g| (l, g.0));
    let of_family = |family: &str| {
        let near = INDEX
            .iter()
            .filter(|e| e.family == family)
            .min_by_key(|e| {
                if e.range.is_some() {
                    0
                } else {
                    distance(e.weight, weight)
                }
            })?;
        load(near, weight)
    };
    families(lang, c)
        .filter_map(of_family)
        .find_map(has)
        .or_else(|| {
            INDEX
                .iter()
                .filter(|e| !e.family.starts_with('.') && e.family != "LastResort")
                .find_map(|e| has(load(e, weight)?))
        })
}

/// Letters that take no room and are drawn by no font.
fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// One letter at size 1: its font and glyph, and how far it moves the pen.
#[derive(Clone, Copy)]
struct Letter {
    from: &'static Loaded,
    id: u16,
    wide: f32,
}

fn letter(lang: &str, weight: u16, c: char) -> Option<Letter> {
    #[cfg(test)]
    if LATIN_ONLY.get() && !c.is_ascii() {
        return None;
    }
    type Known = HashMap<(u16, char), Option<Letter>>;
    static KNOWN: LazyLock<Mutex<HashMap<String, Known>>> = LazyLock::new(Mutex::default);
    let mut known = lock(&KNOWN);
    if !known.contains_key(lang) {
        known.insert(lang.to_string(), HashMap::new());
    }
    *known.get_mut(lang)?.entry((weight, c)).or_insert_with(|| {
        // A font without the narrow spaces of French still has the plain one.
        let (from, id) = find(lang, weight, if c.is_whitespace() { ' ' } else { c })?;
        let own = f32::from(from.face.glyph_hor_advance(ttf_parser::GlyphId(id))?)
            / f32::from(from.face.units_per_em());
        Some(Letter {
            from,
            id,
            wide: if matches!(c, '\u{202f}' | '\u{2009}') {
                own * 0.7
            } else {
                own
            },
        })
    })
}

/// Text cut where the font changes, each piece ready to draw, with its width at size 1.
pub struct Run {
    pub font: Font,
    pub glyphs: Vec<KrillaGlyph>,
    pub width: f32,
}

pub fn runs(lang: &str, weight: u16, text: &str) -> Vec<Run> {
    let mut out: Vec<(*const Loaded, Run)> = Vec::new();
    for (at, c) in text.char_indices().filter(|(_, c)| !unseen(*c)) {
        // A sign without a shape still shows that something stood there. A paper that lacks a letter is not made at all.
        let Some(l) = letter(lang, weight, c).or_else(|| letter(lang, weight, '?')) else {
            continue;
        };
        if out
            .last()
            .is_none_or(|(last, _)| !std::ptr::eq(*last, l.from))
        {
            out.push((
                l.from,
                Run {
                    font: l.from.font.clone(),
                    glyphs: vec![],
                    width: 0.0,
                },
            ));
        }
        let (_, run) = out.last_mut().expect("just added");
        run.glyphs.push(KrillaGlyph::new(
            GlyphId::new(l.id.into()),
            l.wide,
            0.0,
            0.0,
            0.0,
            at..at + c.len_utf8(),
            None,
        ));
        run.width += l.wide;
    }
    out.into_iter().map(|(_, run)| run).collect()
}

pub fn width(lang: &str, weight: u16, size: f32, text: &str) -> f32 {
    // Without any font the paper on the screen still needs a guess to break its lines by.
    let guess = |c: char| if c.is_ascii() { 0.55 } else { 1.0 };
    size * text
        .chars()
        .filter(|c| !unseen(*c))
        .map(|c| letter(lang, weight, c).map_or_else(|| guess(c), |l| l.wide))
        .sum::<f32>()
}

/// Whether a letter or digit of the text is in no font of this computer, as Korean on a Linux without Korean fonts.
pub fn lacks(lang: &str, weight: u16, text: &str) -> bool {
    text.chars()
        .any(|c| c.is_alphanumeric() && letter(lang, weight, c).is_none())
}

#[cfg(test)]
thread_local! {
    /// Makes this computer one that has only ASCII letters, for the test of what happens there.
    pub static LATIN_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs a test with the fonts of this computer, and as one that has only ASCII letters. The computers that build for Linux are such.
#[cfg(test)]
pub fn with_and_without(test: impl Fn()) {
    for only in [false, true] {
        LATIN_ONLY.set(only);
        test();
    }
    LATIN_ONLY.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_weight_is_picked_like_a_browser() {
        let pick = |want: u16, have: &[u16]| {
            have.iter()
                .copied()
                .min_by_key(|h| distance(*h, want))
                .unwrap()
        };
        assert_eq!(
            (
                pick(600, &[400, 500, 700]),
                pick(300, &[200, 400]),
                pick(400, &[300, 500]),
                pick(600, &[300, 400])
            ),
            (700, 200, 500, 400)
        );
    }

    #[test]
    fn every_letter_of_a_text_is_drawn_once() {
        if lacks("en", 400, "Total 1,234 é ñ ã") {
            return;
        }
        let text = "Total 1,234 é ñ ã";
        for lang in plugin_kit::LANGS {
            let runs = runs(lang, 400, text);
            assert_eq!(
                runs.iter().map(|r| r.glyphs.len()).sum::<usize>(),
                text.chars().count(),
                "{lang}"
            );
            let wide = runs.iter().map(|r| r.width).sum::<f32>();
            assert!(
                (wide * 10.0 - width(lang, 400, 10.0, text)).abs() < 0.01,
                "{lang}"
            );
            // Numbers under each other line up.
            assert_eq!(
                width(lang, 400, 10.0, "1111"),
                width(lang, 400, 10.0, "0000"),
                "{lang}"
            );
        }
        assert_eq!(width("ko", 400, 10.0, "\u{200b}\u{fe0f}\n"), 0.0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn letters_of_seven_languages_have_a_font() {
        for lang in plugin_kit::LANGS {
            for c in "가힣直骨海語语のカ漢简€₩￥é½😀".chars() {
                assert!(letter(lang, 400, c).is_some(), "{lang} {c}");
            }
        }
        // Japanese and Chinese do not share the shape of this character.
        let font = |lang: &str| letter(lang, 400, '直').map(|l| l.from as *const Loaded);
        assert_ne!(font("ja"), font("zh-Hans"));
    }
}
