//! The fonts of this computer. The plugin brings none along: every character is drawn with the first font that has it.
use krilla::text::{Font, Tag};
use memmap2::Mmap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use ttf_parser::GlyphId;

pub struct Face {
    parsed: ttf_parser::Face<'static>,
    pub font: Font,
}

/// A regular face with the bold one of the same family.
struct Family {
    group: Group,
    regular: Face,
    bold: Option<Face>,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Latin,
    Korean,
    Japanese,
    Chinese,
    Any,
}
use Group::{Any, Chinese, Japanese, Korean, Latin};

type Named = (Group, &'static str, u32, &'static str, u32);

/// Regular and bold file of families that come with a system, each with the number of the face in a collection.
const NAMED: &[Named] = &[
    (Latin, "HelveticaNeue.ttc", 0, "HelveticaNeue.ttc", 1),
    (Latin, "Helvetica.ttc", 0, "Helvetica.ttc", 1),
    (Korean, "AppleSDGothicNeo.ttc", 0, "AppleSDGothicNeo.ttc", 4),
    (Korean, "Supplemental/AppleGothic.ttf", 0, "", 0),
    (
        Japanese,
        "ヒラギノ角ゴシック W3.ttc",
        0,
        "ヒラギノ角ゴシック W6.ttc",
        0,
    ),
    (
        Chinese,
        "Hiragino Sans GB.ttc",
        0,
        "Hiragino Sans GB.ttc",
        2,
    ),
    (Chinese, "STHeiti Light.ttc", 1, "STHeiti Medium.ttc", 1),
    (
        Latin,
        "Supplemental/Arial.ttf",
        0,
        "Supplemental/Arial Bold.ttf",
        0,
    ),
    (Any, "Supplemental/Arial Unicode.ttf", 0, "", 0),
    (Any, "Arial Unicode.ttf", 0, "", 0),
    (Any, "Apple Symbols.ttf", 0, "", 0),
    (Latin, "segoeui.ttf", 0, "segoeuib.ttf", 0),
    (Latin, "arial.ttf", 0, "arialbd.ttf", 0),
    (Korean, "malgun.ttf", 0, "malgunbd.ttf", 0),
    (Korean, "gulim.ttc", 0, "", 0),
    (Japanese, "YuGothR.ttc", 0, "YuGothB.ttc", 0),
    (Japanese, "meiryo.ttc", 0, "meiryob.ttc", 0),
    (Japanese, "msgothic.ttc", 0, "", 0),
    (Chinese, "msyh.ttc", 0, "msyhbd.ttc", 0),
    (Chinese, "simsun.ttc", 0, "", 0),
    (Any, "seguisym.ttf", 0, "", 0),
    (
        Latin,
        "truetype/noto/NotoSans-Regular.ttf",
        0,
        "truetype/noto/NotoSans-Bold.ttf",
        0,
    ),
    (
        Latin,
        "noto/NotoSans-Regular.ttf",
        0,
        "noto/NotoSans-Bold.ttf",
        0,
    ),
    (
        Latin,
        "truetype/liberation/LiberationSans-Regular.ttf",
        0,
        "truetype/liberation/LiberationSans-Bold.ttf",
        0,
    ),
    (
        Latin,
        "liberation-sans/LiberationSans-Regular.ttf",
        0,
        "liberation-sans/LiberationSans-Bold.ttf",
        0,
    ),
    (
        Latin,
        "truetype/dejavu/DejaVuSans.ttf",
        0,
        "truetype/dejavu/DejaVuSans-Bold.ttf",
        0,
    ),
    (Latin, "TTF/DejaVuSans.ttf", 0, "TTF/DejaVuSans-Bold.ttf", 0),
    (
        Korean,
        "truetype/nanum/NanumGothic.ttf",
        0,
        "truetype/nanum/NanumGothicBold.ttf",
        0,
    ),
];

/// Where Noto Sans CJK is on Linux. One file has all of them: Japanese, Korean, simplified Chinese.
const NOTO_CJK: &[(&str, &str)] = &[
    (
        "opentype/noto/NotoSansCJK-Regular.ttc",
        "opentype/noto/NotoSansCJK-Bold.ttc",
    ),
    (
        "noto-cjk/NotoSansCJK-Regular.ttc",
        "noto-cjk/NotoSansCJK-Bold.ttc",
    ),
    (
        "google-noto-cjk/NotoSansCJK-Regular.ttc",
        "google-noto-cjk/NotoSansCJK-Bold.ttc",
    ),
    (
        "google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
        "google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    ),
];

const REGULAR: f32 = 400.0;
const BOLD: f32 = 600.0;

fn folders() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        ["/System/Library/Fonts", "/Library/Fonts"]
            .map(PathBuf::from)
            .into()
    } else if cfg!(windows) {
        let windows =
            std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        vec![windows.join("Fonts")]
    } else {
        // Fonts a person installs on Linux land in the home folder.
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let own = home
            .iter()
            .flat_map(|h| [h.join(".local/share/fonts"), h.join(".fonts")]);
        ["/usr/share/fonts", "/usr/local/share/fonts"]
            .map(PathBuf::from)
            .into_iter()
            .chain(own)
            .collect()
    }
}

/// The bytes of a font file, kept for as long as the plugin runs: each file is opened once.
fn bytes(path: &Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: a font file, which an update replaces and does not change in place.
    let map = unsafe { Mmap::map(&file) }.ok()?;
    Some(Box::leak(Box::new(map)))
}

fn face(data: &'static [u8], index: u32, weight: f32) -> Option<Face> {
    let mut parsed = ttf_parser::Face::parse(data, index).ok()?;
    let tables = parsed.tables();
    if tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none() {
        return None;
    }
    let font = if parsed
        .set_variation(ttf_parser::Tag::from_bytes(b"wght"), weight)
        .is_some()
    {
        Font::new_variable(data.into(), index, &[(Tag::new(b"wght"), weight)])
    } else {
        Font::new(data.into(), index)
    }?;
    Some(Face { parsed, font })
}

fn named() -> Vec<Family> {
    let folders = folders();
    let mut files: HashMap<&str, Option<&'static [u8]>> = HashMap::new();
    let mut open = |name: &'static str, index: u32, weight: f32| -> Option<Face> {
        let data = *files.entry(name).or_insert_with(|| {
            folders
                .iter()
                .map(|f| f.join(name))
                .find(|p| p.is_file())
                .and_then(|p| bytes(&p))
        });
        face(data?, index, weight)
    };
    let mut out = vec![];
    for (group, regular, at, bold, bold_at) in NAMED {
        if let Some(regular) = open(regular, *at, REGULAR) {
            out.push(Family {
                group: *group,
                regular,
                bold: if bold.is_empty() {
                    None
                } else {
                    open(bold, *bold_at, BOLD)
                },
            });
        }
    }
    for (regular, bold) in NOTO_CJK {
        for (index, group) in [Japanese, Korean, Chinese].into_iter().enumerate() {
            if let Some(regular) = open(regular, index as u32, REGULAR) {
                out.push(Family {
                    group,
                    regular,
                    bold: open(bold, index as u32, BOLD),
                });
            }
        }
    }
    out
}

/// Every other font of the system, for a character none of the named ones has.
fn others() -> Vec<Family> {
    let mut out = vec![];
    let mut left: Vec<(PathBuf, u8)> = folders().into_iter().map(|f| (f, 0)).collect();
    while let Some((folder, deep)) = left.pop() {
        let Ok(found) = std::fs::read_dir(&folder) else {
            continue;
        };
        for path in found.filter_map(|e| Some(e.ok()?.path())) {
            if path.is_dir() {
                if deep < 4 {
                    left.push((path, deep + 1));
                }
                continue;
            }
            let kind = path.extension().map(|e| e.to_ascii_lowercase());
            // It has a picture of its own for every character there is.
            let last_resort = path
                .file_stem()
                .is_some_and(|n| n.to_string_lossy().starts_with("LastResort"));
            if last_resort || !kind.is_some_and(|k| ["ttf", "otf", "ttc"].iter().any(|e| k == *e)) {
                continue;
            }
            let Some(regular) = bytes(&path).and_then(|data| face(data, 0, REGULAR)) else {
                continue;
            };
            if !regular.parsed.is_italic() {
                out.push(Family {
                    group: Any,
                    regular,
                    bold: None,
                });
            }
        }
    }
    out
}

static NAMED_FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();
static OTHER_FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();

/// One character as it is drawn. `wide` is its advance at size 1.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub face: &'static Face,
    pub glyph: u32,
    pub wide: f32,
}

/// The fonts in the order a language reads best in, with what was already looked up.
pub struct Fonts {
    order: Vec<&'static Family>,
    seen: RefCell<HashMap<(char, bool), Option<Drawn>>>,
    fallback: Drawn,
}

fn has(face: &'static Face, c: char) -> Option<Drawn> {
    let glyph = face.parsed.glyph_index(c)?;
    (glyph != GlyphId(0)).then(|| Drawn {
        face,
        glyph: glyph.0.into(),
        wide: f32::from(face.parsed.glyph_hor_advance(glyph).unwrap_or(0))
            / face.font.units_per_em(),
    })
}

/// Letters, digits and the signs of an amount: with a question mark in their place a paper says something else.
fn must_be_right(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '\u{2212}' | '\u{A2}'..='\u{A5}' | '\u{20A0}'..='\u{20CF}' | '\u{FFE0}'..='\u{FFE6}')
}

#[cfg(test)]
thread_local! {
    /// Makes this computer one whose fonts have only ASCII, as a Linux without Korean fonts nearly is.
    pub static ASCII_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Fonts {
    /// None when this computer has no font the plugin can read.
    pub fn new(lang: &str) -> Option<Self> {
        let named = NAMED_FAMILIES.get_or_init(named);
        let first = match lang {
            "ko" => [Korean, Latin, Japanese, Chinese],
            "ja" => [Japanese, Latin, Korean, Chinese],
            "zh-Hans" => [Chinese, Latin, Japanese, Korean],
            _ => [Latin, Korean, Japanese, Chinese],
        };
        let mut order: Vec<&Family> = first
            .into_iter()
            .chain([Any])
            .flat_map(|g| named.iter().filter(move |f| f.group == g))
            .collect();
        if order.is_empty() {
            order = OTHER_FAMILIES.get_or_init(others).iter().collect();
        }
        let fallback = order.iter().find_map(|f| has(&f.regular, '?'))?;
        Some(Fonts {
            order,
            seen: RefCell::default(),
            fallback,
        })
    }

    pub fn find(&self, c: char, bold: bool) -> Drawn {
        self.look(c, bold).unwrap_or(self.fallback)
    }

    /// Whether a character that must be right is in no font of this computer.
    pub fn lacks(&self, text: &str, bold: bool) -> bool {
        text.chars()
            .any(|c| must_be_right(c) && self.look(c, bold).is_none())
    }

    fn look(&self, c: char, bold: bool) -> Option<Drawn> {
        #[cfg(test)]
        if ASCII_ONLY.get() && !c.is_ascii() {
            return None;
        }
        if let Some(d) = self.seen.borrow().get(&(c, bold)) {
            return *d;
        }
        let of = |f: &'static Family| {
            if bold {
                f.bold
                    .as_ref()
                    .and_then(|b| has(b, c))
                    .or_else(|| has(&f.regular, c))
            } else {
                has(&f.regular, c)
            }
        };
        let drawn = self
            .order
            .iter()
            .find_map(|f| of(f))
            .or_else(|| OTHER_FAMILIES.get_or_init(others).iter().find_map(of));
        self.seen.borrow_mut().insert((c, bold), drawn);
        drawn
    }

    pub fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        text.chars().map(|c| self.find(c, bold).wide).sum::<f32>() * size
    }
}

/// Hangul typed as separate letters, as macOS keeps it in the names of files, put together again. Characters that draw nothing go.
pub fn tidy(text: &str) -> String {
    let mut out: Vec<char> = vec![];
    for c in text.chars() {
        let n = c as u32;
        let last = out.last().map_or(0, |c| *c as u32);
        let joined = match n {
            0x1161..=0x1175 if (0x1100..=0x1112).contains(&last) => {
                Some(0xAC00 + ((last - 0x1100) * 21 + n - 0x1161) * 28)
            }
            0x11A8..=0x11C2
                if (0xAC00..=0xD7A3).contains(&last) && (last - 0xAC00).is_multiple_of(28) =>
            {
                Some(last + n - 0x11A7)
            }
            _ => None,
        };
        if let Some(joined) = joined.and_then(char::from_u32) {
            out.pop();
            out.push(joined);
        } else if c == '\t' {
            out.push(' ');
        } else if !(c.is_control() && c != '\n')
            && !matches!(n, 0x200B..=0x200F | 0x2060 | 0xFE00..=0xFE0F | 0xFEFF)
        {
            out.push(c);
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: &str = "가힣한글 日本語の請求書 办公椅 éàñüçãß €₩¥£ − · – × 1a";

    fn is_itself(fonts: &Fonts, c: char) -> bool {
        let d = fonts.find(c, true);
        d.face
            .parsed
            .glyph_index(c)
            .is_some_and(|g| u32::from(g.0) == d.glyph)
    }

    // Linux has all of these only when somebody has installed them.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn every_character_has_a_font() {
        for lang in plugin_kit::LANGS {
            let fonts = Fonts::new(lang).unwrap();
            for c in LETTERS.chars() {
                assert!(is_itself(&fonts, c), "{lang}: {c}");
            }
        }
    }

    #[test]
    fn a_character_that_is_not_drawn_as_itself_is_told() {
        for only in [false, true] {
            ASCII_ONLY.set(only);
            for lang in plugin_kit::LANGS {
                let Some(fonts) = Fonts::new(lang) else {
                    continue;
                };
                for c in LETTERS.chars().filter(|c| must_be_right(*c)) {
                    let lacks = fonts.lacks(&c.to_string(), true);
                    assert_eq!(is_itself(&fonts, c), !lacks, "{lang}: {c}");
                    assert!(!only || c.is_ascii() || lacks, "{lang}: {c}");
                }
                assert!(!fonts.lacks("Total 1,234 · – ×", false), "{lang}");
            }
        }
    }

    #[test]
    fn puts_hangul_together() {
        assert_eq!(
            tidy("\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.pdf"),
            "한글.pdf"
        );
        assert_eq!(tidy("a\u{200b}b\tc\u{7}\n"), "ab c\n");
    }
}
