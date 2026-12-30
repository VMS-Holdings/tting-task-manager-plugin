//! The paper's own fonts: which one draws a character, and how wide it is there. The screen loads the same files, without
//! kerning or ligatures, so a line is as long there as it is here.
use krilla::text::{Font, Tag};
use skrifa::instance::{Location, Size};
use skrifa::setting::VariationSetting;
use skrifa::{FontRef, MetadataProvider};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// `(name, file, weight)`. The weight is there for files that hold every weight.
pub const FACES: [(&str, &str, Option<u16>); 40] = [
    ("SourceSerif4-Regular", "SourceSerif4-Regular.ttf", None),
    ("SourceSerif4-Bold", "SourceSerif4-Bold.ttf", None),
    ("SourceSerif4-Italic", "SourceSerif4-Italic.ttf", None),
    ("SourceSerif4-BoldItalic", "SourceSerif4-BoldItalic.ttf", None),
    ("SourceSans3-Regular", "SourceSans3-Regular.ttf", None),
    ("SourceSans3-Bold", "SourceSans3-Bold.ttf", None),
    ("SourceSans3-Italic", "SourceSans3-Italic.ttf", None),
    ("SourceSans3-BoldItalic", "SourceSans3-BoldItalic.ttf", None),
    ("Tinos-Regular", "Tinos-Regular.ttf", None),
    ("Tinos-Bold", "Tinos-Bold.ttf", None),
    ("Tinos-Italic", "Tinos-Italic.ttf", None),
    ("Tinos-BoldItalic", "Tinos-BoldItalic.ttf", None),
    ("Carlito-Regular", "Carlito-Regular.ttf", None),
    ("Carlito-Bold", "Carlito-Bold.ttf", None),
    ("Carlito-Italic", "Carlito-Italic.ttf", None),
    ("Carlito-BoldItalic", "Carlito-BoldItalic.ttf", None),
    ("ComicNeue-Regular", "ComicNeue-Regular.ttf", None),
    ("ComicNeue-Bold", "ComicNeue-Bold.ttf", None),
    ("ComicNeue-Italic", "ComicNeue-Italic.ttf", None),
    ("ComicNeue-BoldItalic", "ComicNeue-BoldItalic.ttf", None),
    ("CourierPrime-Regular", "CourierPrime-Regular.ttf", None),
    ("CourierPrime-Bold", "CourierPrime-Bold.ttf", None),
    ("CourierPrime-Italic", "CourierPrime-Italic.ttf", None),
    ("CourierPrime-BoldItalic", "CourierPrime-BoldItalic.ttf", None),
    ("RobotoMono-Regular", "RobotoMono-Regular.ttf", None),
    ("RobotoMono-Bold", "RobotoMono-Bold.ttf", None),
    ("RobotoMono-Italic", "RobotoMono-Italic.ttf", None),
    ("RobotoMono-BoldItalic", "RobotoMono-BoldItalic.ttf", None),
    ("NotoSansKR-Regular", "NotoSansKR.ttf", Some(400)),
    ("NotoSansKR-Bold", "NotoSansKR.ttf", Some(700)),
    ("NotoSansJP-Regular", "NotoSansJP.ttf", Some(400)),
    ("NotoSansJP-Bold", "NotoSansJP.ttf", Some(700)),
    ("NotoSansSC-Regular", "NotoSansSC.ttf", Some(400)),
    ("NotoSansSC-Bold", "NotoSansSC.ttf", Some(700)),
    ("NotoSerifKR-Regular", "NotoSerifKR.ttf", Some(400)),
    ("NotoSerifKR-Bold", "NotoSerifKR.ttf", Some(700)),
    ("NotoSerifJP-Regular", "NotoSerifJP.ttf", Some(400)),
    ("NotoSerifJP-Bold", "NotoSerifJP.ttf", Some(700)),
    ("NotoSerifSC-Regular", "NotoSerifSC.ttf", Some(400)),
    ("NotoSerifSC-Bold", "NotoSerifSC.ttf", Some(700)),
];
const SANS_CJK: usize = 28;
const SERIF_CJK: usize = 34;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    /// First of the four faces of the chosen font.
    pub base: usize,
    pub bold: bool,
    pub italic: bool,
}

/// A character on paper: its face, its glyph, its width in em, and whether an upright glyph is slanted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub face: usize,
    pub glyph: u32,
    pub wide: f64,
    pub skew: bool,
    pub missing: bool,
}

struct Loaded {
    font: FontRef<'static>,
    at: Location,
    em: f64,
    krilla: Font,
}

static DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn look_in(dir: PathBuf) {
    *DIR.write().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

fn bytes(file: &'static str) -> Option<&'static [u8]> {
    static FILES: Mutex<Vec<(&str, &[u8])>> = Mutex::new(vec![]);
    let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, b)) = files.iter().find(|(name, _)| *name == file) {
        return (!b.is_empty()).then_some(*b);
    }
    let dir = DIR.read().unwrap_or_else(|e| e.into_inner()).clone()?;
    // A missing file is kept as an empty one, so it is looked for and complained about once.
    let read = std::fs::read(dir.join(file)).inspect_err(|e| eprintln!("font {file}: {e}")).unwrap_or_default();
    let b: &'static [u8] = Box::leak(read.into_boxed_slice());
    files.push((file, b));
    (!b.is_empty()).then_some(b)
}

fn face(n: usize) -> Option<&'static Loaded> {
    static ALL: [OnceLock<Loaded>; FACES.len()] = [const { OnceLock::new() }; FACES.len()];
    if let Some(f) = ALL[n].get() {
        return Some(f);
    }
    let (_, file, weight) = FACES[n];
    let data = bytes(file)?;
    let font = FontRef::new(data).ok()?;
    let at = font.axes().location(weight.map(|w| VariationSetting::new(skrifa::Tag::new(b"wght"), f32::from(w))));
    let em = f64::from(font.metrics(Size::unscaled(), &at).units_per_em);
    let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(data);
    let krilla = match weight {
        Some(w) => Font::new_variable(shared.into(), 0, &[(Tag::new(b"wght"), f32::from(w))]),
        None => Font::new(shared.into(), 0),
    }?;
    Some(ALL[n].get_or_init(|| Loaded { font, at, em, krilla }))
}

pub fn krilla(n: usize) -> Option<Font> {
    face(n).map(|f| f.krilla.clone())
}

pub fn seek(n: usize, c: char) -> Option<(u32, f64)> {
    let f = face(n)?;
    let g = f.font.charmap().map(c).filter(|g| g.to_u32() != 0)?;
    let wide = f.font.glyph_metrics(Size::unscaled(), &f.at).advance_width(g)?;
    Some((g.to_u32(), f64::from(wide) / f.em))
}

pub fn base(font: &str) -> usize {
    match font {
        "sans" => 4,
        "classic" => 8,
        "round" => 12,
        "hand" => 16,
        "typewriter" => 20,
        "mono" => 24,
        _ => 0,
    }
}

pub fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{a960}'..='\u{a97f}' | '\u{ac00}'..='\u{d7ff}')
}

pub fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}')
}

/// Drawn by an East Asian font first.
pub fn is_wide(c: char) -> bool {
    is_hangul(c) || is_kana(c) || matches!(c, '\u{2e80}'..='\u{303f}' | '\u{3100}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{323af}')
}

/// Joins a picture together and draws nothing itself.
pub fn is_silent(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ad}')
}

/// The marks of one resume, looked up once.
pub struct Fonts {
    lang: String,
    seen: HashMap<(Style, char), Mark>,
}

impl Fonts {
    pub fn new(lang: &str) -> Self {
        Fonts { lang: lang.into(), seen: HashMap::new() }
    }

    pub fn mark(&mut self, c: char, style: Style) -> Mark {
        if let Some(m) = self.seen.get(&(style, c)) {
            return *m;
        }
        let m = self.find(c, style);
        self.seen.insert((style, c), m);
        m
    }

    pub fn space_in(&self, face: usize) -> Option<Mark> {
        seek(face, ' ').map(|(glyph, wide)| Mark { face, glyph, wide, skew: false, missing: false })
    }

    fn east(&self, c: char, style: Style) -> [usize; 3] {
        let first = if matches!(style.base, 0 | 8) { SERIF_CJK } else { SANS_CJK } + usize::from(style.bold);
        let order = match self.lang.as_str() {
            _ if is_hangul(c) => [0, 2, 4],
            _ if is_kana(c) => [2, 0, 4],
            "ko" => [0, 2, 4],
            "zh-Hans" => [4, 2, 0],
            _ => [2, 4, 0],
        };
        order.map(|n| first + n)
    }

    fn find(&self, c: char, style: Style) -> Mark {
        let turn = usize::from(style.bold) + 2 * usize::from(style.italic);
        let own = [style.base + turn];
        let east = self.east(c, style);
        let others = [4, 8, 12, 0].map(|b| b + turn);
        let try_in = |faces: &[usize]| {
            faces.iter().find_map(|n| {
                let (glyph, wide) = seek(*n, c)?;
                Some(Mark { face: *n, glyph, wide, skew: style.italic && *n >= SANS_CJK, missing: false })
            })
        };
        let found = if is_wide(c) { try_in(&east).or_else(|| try_in(&own)) } else { try_in(&own).or_else(|| try_in(&others)).or_else(|| try_in(&east)) };
        found.or_else(|| try_in(&others)).unwrap_or_else(|| {
            let n = SANS_CJK + usize::from(style.bold);
            let (glyph, wide) = seek(n, '□').unwrap_or((0, 1.0));
            Mark { face: n, glyph, wide, skew: false, missing: true }
        })
    }
}
