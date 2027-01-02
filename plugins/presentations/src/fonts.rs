//! The computer's own fonts: which one draws a letter in which language, and how wide text is.
//! The name and the weight found here go into the SVG, so the screen, the PNG and the PDF use the same font.
use fontdb::{Database, ID};
use plugin_kit::rpc::lock;
use plugin_kit::serde_json::{Value, json};
use rustybuzz::{Face as Shape, UnicodeBuffer, ttf_parser};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

#[cfg(target_os = "macos")]
const FOLDERS: [&str; 2] = ["/System/Library/Fonts", "/Library/Fonts"];
#[cfg(target_os = "windows")]
const FOLDERS: [&str; 1] = ["C:\\Windows\\Fonts"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FOLDERS: [&str; 2] = ["/usr/share/fonts", "/usr/local/share/fonts"];
/// Where macOS keeps everything it downloads later; only its font folders are looked into.
const DOWNLOADED: &str = "/System/Library/AssetsV2";

/// The letters of a theme's titles. Everything else is `Sans`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Sans,
    Serif,
    Mono,
    Heavy,
}

impl Face {
    pub fn of(name: &str) -> Face {
        match name {
            "serif" => Face::Serif,
            "mono" => Face::Mono,
            "heavy" => Face::Heavy,
            _ => Face::Sans,
        }
    }
    /// The weight of a title.
    pub fn bold(self) -> u16 {
        if self == Face::Heavy { 900 } else { 700 }
    }
}

const SANS: &[&str] = &["Helvetica Neue", "Segoe UI", "Inter", "Noto Sans", "Open Sans", "Roboto", "Ubuntu", "Cantarell", "Liberation Sans", "DejaVu Sans", "Arial"];
const SERIF: &[&str] = &["Charter", "Georgia", "Cambria", "Noto Serif", "Source Serif 4", "Liberation Serif", "DejaVu Serif", "Times New Roman"];
const MONO: &[&str] = &["Menlo", "Cascadia Mono", "Consolas", "JetBrains Mono", "Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono", "Courier New"];
const HEAVY: &[&str] = &["Avenir Next", "Segoe UI Black", "Arial Black", "Inter", "Noto Sans"];
const KO: &[&str] = &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR", "Nanum Gothic", "NanumGothic", "NanumBarunGothic", "UnDotum"];
const KO_SERIF: &[&str] = &["Nanum Myeongjo", "NanumMyeongjo", "Noto Serif CJK KR", "Noto Serif KR", "Batang", "AppleMyungjo", "UnBatang"];
const JA: &[&str] = &["Hiragino Sans", "Yu Gothic UI", "Yu Gothic", "Meiryo", "Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAGothic", "TakaoGothic", "VL Gothic"];
const JA_SERIF: &[&str] = &["Hiragino Mincho ProN", "YuMincho", "Yu Mincho", "Noto Serif CJK JP", "Noto Serif JP", "MS Mincho", "IPAexMincho"];
const ZH: &[&str] = &[
    "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback",
];
const ZH_SERIF: &[&str] = &["Songti SC", "Noto Serif CJK SC", "Noto Serif SC", "Source Han Serif SC", "SimSun"];
const TH: &[&str] = &["Thonburi", "Leelawadee UI", "Noto Sans Thai", "Loma", "Garuda", "Tahoma"];
const TH_SERIF: &[&str] = &["Noto Serif Thai"];
const SIGNS: &[&str] = &["Apple Symbols", "Segoe UI Symbol", "Noto Sans Symbols2", "Noto Sans Symbols", "Arial Unicode MS", "Zapf Dingbats"];
const EMOJI: &[&str] = &["Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji"];

/// Letters a font must have to stand first in a language, so that one word is not drawn by two fonts.
fn letters_of(lang: &str) -> &'static str {
    match lang {
        "vi" => "àáảãạăằắẳẵặâầấẩẫậèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵđĐ",
        "tr" => "aıİğĞşŞçöü",
        "fr" => "aéèêëàâîïôûùçœ",
        "de" => "aäöüßÄÖÜ",
        "es" | "pt-BR" | "it" => "aáéíóúñãõçàèìòù¿¡",
        _ => "a",
    }
}

/// The fonts of the computer without the hidden ones, which a web page cannot name.
static BASE: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut db = Database::new();
    for folder in FOLDERS {
        db.load_fonts_dir(folder);
    }
    for entry in Path::new(DOWNLOADED).read_dir().into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().contains("Font") {
            db.load_fonts_dir(entry.path());
        }
    }
    let hidden = |f: &fontdb::FaceInfo| f.families.first().is_none_or(|(name, _)| name.starts_with('.') || name == "LastResort");
    let gone: Vec<ID> = db.faces().filter(|f| hidden(f)).map(|f| f.id).collect();
    for id in gone {
        db.remove_face(id);
    }
    Arc::new(db)
});

pub fn database() -> Arc<Database> {
    BASE.clone()
}

pub struct Font {
    /// As it is written in `font-family`.
    pub family: String,
    pub weight: u16,
    /// Of the size, from the baseline up and down.
    pub up: f32,
    pub down: f32,
    shape: Shape<'static>,
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.family, self.weight)
    }
}

impl Font {
    fn has(&self, c: char) -> bool {
        unseen(c) || self.shape.glyph_index(if c == '\u{a0}' || c == '\u{202f}' { ' ' } else { c }).is_some_and(|g| g.0 != 0)
    }
    fn has_all(&self, text: &str) -> bool {
        text.chars().all(|c| self.has(c))
    }
}

/// Letters that take no room of their own.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

fn load(family: &str, weight: u16) -> Option<&'static Font> {
    type Known = HashMap<(String, u16), Option<&'static Font>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (family.to_string(), weight);
    if let Some(known) = lock(&KNOWN).get(&key) {
        return *known;
    }
    let found = read(family, weight);
    *lock(&KNOWN).entry(key).or_insert(found)
}

fn read(family: &str, weight: u16) -> Option<&'static Font> {
    let id = BASE.query(&fontdb::Query { families: &[fontdb::Family::Name(family)], weight: fontdb::Weight(weight), ..Default::default() })?;
    let info = BASE.face(id)?;
    let (source, index) = BASE.face_source(id)?;
    let data: &'static [u8] = match source {
        fontdb::Source::Binary(_) => return None,
        fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => {
            let file = std::fs::File::open(path).ok()?;
            // SAFETY: a system font is replaced as a whole file by the system, never written in place.
            Box::leak(Box::new(unsafe { memmap2::Mmap::map(&file) }.ok()?))
        }
    };
    let mut shape = Shape::from_slice(data, index)?;
    let tag = ttf_parser::Tag::from_bytes(b"wght");
    let weight = match shape.variation_axes().into_iter().find(|a| a.tag == tag) {
        Some(axis) => {
            let at = f32::from(weight).clamp(axis.min_value, axis.max_value);
            shape.set_variations(&[rustybuzz::Variation { tag, value: at }]);
            at as u16
        }
        None => info.weight.0,
    };
    let em = shape.units_per_em() as f32;
    let (up, down) = (f32::from(shape.ascender()) / em, -f32::from(shape.descender()) / em);
    Some(Box::leak(Box::new(Font { family: family.to_string(), weight, up, down, shape })))
}

/// The names to look through for a language, best first.
fn names(face: Face, lang: &str, weight: u16) -> Vec<&'static str> {
    let latin: Vec<&str> = {
        let own = match face {
            Face::Sans => SANS,
            Face::Serif => SERIF,
            Face::Mono => MONO,
            Face::Heavy => HEAVY,
        };
        let (whole, part): (Vec<&str>, Vec<&str>) = own.iter().chain(SANS).partition(|n| load(n, weight).is_some_and(|f| f.has_all(letters_of(lang))));
        whole.into_iter().chain(part).collect()
    };
    let serif = face == Face::Serif;
    let local = |plain: &'static [&'static str], own: &'static [&'static str]| -> Vec<&'static str> { if serif { [own, plain].concat() } else { plain.to_vec() } };
    let (ko, ja, zh, th) = (local(KO, KO_SERIF), local(JA, JA_SERIF), local(ZH, ZH_SERIF), local(TH, TH_SERIF));
    let mono = face == Face::Mono;
    let order: Vec<Vec<&str>> = match lang {
        "ko" if !mono => vec![ko, latin, ja, zh, th],
        "ko" => vec![latin, ko, ja, zh, th],
        "ja" if !mono => vec![ja, latin, ko, zh, th],
        "ja" => vec![latin, ja, ko, zh, th],
        "zh-Hans" if !mono => vec![zh, latin, ja, ko, th],
        "zh-Hans" => vec![latin, zh, ja, ko, th],
        "th" if !mono => vec![th, latin, ko, ja, zh],
        "th" => vec![latin, th, ko, ja, zh],
        _ => vec![latin, ko, ja, zh, th],
    };
    order.into_iter().flatten().chain(SIGNS.iter().copied()).chain(EMOJI.iter().copied()).collect()
}

/// The fonts of a kind of text that this computer has, in the order they are asked.
pub struct Set {
    list: Vec<&'static Font>,
    main: Option<&'static Font>,
    emoji: Option<&'static Font>,
    weight: u16,
    known: Mutex<HashMap<String, Option<&'static Font>>>,
}

pub fn set(face: Face, lang: &str, weight: u16) -> &'static Set {
    type Known = HashMap<(Face, String, u16), &'static Set>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (face, lang.to_string(), weight);
    if let Some(known) = lock(&KNOWN).get(&key) {
        return known;
    }
    let mut list: Vec<&'static Font> = vec![];
    for font in names(face, lang, weight).into_iter().filter_map(|n| load(n, weight)) {
        if !list.iter().any(|f| f.family == font.family) {
            list.push(font);
        }
    }
    // The wide spaces of a mono font do not belong between words of the East, whose letters come from another font.
    let probe = match lang {
        "ko" => '가',
        "ja" => 'あ',
        "zh-Hans" => '汉',
        _ => 'a',
    };
    let main = list.iter().copied().find(|f| f.has(probe));
    let emoji = EMOJI.iter().find_map(|n| load(n, 400));
    let made: &'static Set = Box::leak(Box::new(Set { list, main, emoji, weight, known: Mutex::default() }));
    lock(&KNOWN).entry(key).or_insert(made)
}

fn is_emoji(cluster: &str) -> bool {
    cluster.contains('\u{fe0f}') || cluster.chars().next().is_some_and(|c| matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{231a}'..='\u{231b}' | '\u{23e9}'..='\u{23ec}' | '\u{2705}' | '\u{274c}' | '\u{2728}' | '\u{2b50}' | '\u{2b55}'))
}

impl Set {
    /// The font that sets the height of a line.
    pub fn first(&self) -> Option<&'static Font> {
        self.main.or(self.list.first().copied())
    }

    /// The font for a letter with its marks. A space goes with the letters before it.
    pub fn pick(&self, cluster: &str, before: Option<&'static Font>) -> Option<&'static Font> {
        if let Some(before) = before.filter(|f| cluster.trim().is_empty() && f.has_all(cluster)) {
            return Some(before);
        }
        if let Some(known) = lock(&self.known).get(cluster) {
            return *known;
        }
        let mut found = self.emoji.filter(|f| is_emoji(cluster) && f.has_all(cluster));
        found = found.or_else(|| self.list.iter().copied().find(|f| f.has_all(cluster)));
        let main = cluster.chars().next().unwrap_or(' ');
        found = found.or_else(|| self.list.iter().copied().find(|f| f.has(main)));
        found = found.or_else(|| BASE.faces().filter_map(|f| load(&f.families.first()?.0, self.weight)).find(|f| f.has(main)));
        *lock(&self.known).entry(cluster.to_string()).or_insert(found)
    }

    /// For `font-family` of a text field.
    pub fn css(&self) -> String {
        let rest = self.list.iter().copied().filter(|f| self.main.is_none_or(|m| !std::ptr::eq(m, *f)));
        let mut out: Vec<String> = self.main.into_iter().chain(rest).take(6).map(|f| format!("'{}'", f.family)).collect();
        out.push("sans-serif".into());
        out.join(", ")
    }

    /// The fonts for Latin, East Asian and Thai letters, as PowerPoint names them.
    pub fn office(&self) -> [String; 3] {
        ["a", "가漢", "ก"].map(|probe| probe.chars().find_map(|c| self.pick(&c.to_string(), None)).map(|f| f.family.clone()).unwrap_or_default())
    }
}

/// The width of text at size 1.
pub fn width(font: &'static Font, text: &str) -> f32 {
    type Known = HashMap<(usize, String), f32>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (std::ptr::from_ref(font) as usize, text.to_string());
    if let Some(known) = lock(&KNOWN).get(&key) {
        return *known;
    }
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    let glyphs = rustybuzz::shape(&font.shape, &[], buffer);
    let wide = glyphs.glyph_positions().iter().map(|g| g.x_advance).sum::<i32>() as f32 / font.shape.units_per_em() as f32;
    let mut known = lock(&KNOWN);
    if known.len() > 60_000 {
        known.clear();
    }
    known.insert(key, wide);
    wide
}

/// For `start`: what a text field needs in `font-family` to look like the slide, by the face of the theme.
pub fn families(lang: &str) -> Value {
    json!({ "sans": set(Face::Sans, lang, 400).css(), "serif": set(Face::Serif, lang, 700).css(), "mono": set(Face::Mono, lang, 700).css(), "heavy": set(Face::Heavy, lang, 900).css() })
}

/// Reads the fonts behind the first screen, so that the first slide does not wait.
pub fn warm() {
    std::thread::spawn(|| BASE.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn letters_of_thirteen_languages_have_a_font() {
        for lang in crate::model::DECK_LANGS {
            for face in [Face::Sans, Face::Serif, Face::Mono, Face::Heavy] {
                let set = set(face, lang, face.bold());
                for c in "가힣直骨海語语のカ漢简€₩￥éñãßğışçạấềợưđกขคฟไทยÀ½→★✓".chars() {
                    let font = set.pick(&c.to_string(), None);
                    assert!(font.is_some_and(|f| f.has(c) && !f.family.starts_with('.')), "{lang} {face:?} {c}");
                }
                for emoji in ["😀", "❤️", "👨‍👩‍👧", "🇰🇷", "1️⃣"] {
                    assert!(set.pick(emoji, None).is_some(), "{lang} {emoji}");
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_word_with_marks_is_drawn_by_one_font() {
        for (lang, word) in [("vi", "Phường Đống Đa ấy"), ("tr", "İğneli ışık"), ("fr", "œuvre très été"), ("de", "Größe Übung"), ("th", "ภาษาไทย")] {
            for face in [Face::Sans, Face::Serif, Face::Mono, Face::Heavy] {
                let set = set(face, lang, face.bold());
                let used: std::collections::BTreeSet<_> = word.chars().filter(|c| !c.is_whitespace()).filter_map(|c| set.pick(&c.to_string(), None)).map(|f| &f.family).collect();
                assert_eq!(used.len(), 1, "{lang} {face:?} {used:?}");
            }
        }
    }

    #[test]
    fn a_space_follows_the_letters_before_it() {
        let set = set(Face::Mono, "ko", 700);
        if let Some(ko) = set.pick("가", None) {
            assert!(std::ptr::eq(set.pick(" ", Some(ko)).unwrap(), ko));
        }
    }
}
