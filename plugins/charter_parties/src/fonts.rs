//! The computer's own fonts: which one has a letter and how wide it is. The same widths break the lines on the screen and in the PDF.
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use plugin_kit::rpc::lock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use ttf_parser::{Face, name_id};

/// macOS keeps the fonts it downloads later among other things, so only font folders are walked there.
const DOWNLOADED: &str = "/System/Library/AssetsV2";
#[cfg(target_os = "macos")]
const FOLDERS: &[&str] = &["/System/Library/Fonts", "/Library/Fonts", DOWNLOADED];
#[cfg(target_os = "windows")]
const FOLDERS: &[&str] = &["C:\\Windows\\Fonts"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FOLDERS: &[&str] = &["/usr/share/fonts", "/usr/local/share/fonts"];

const LATIN: &[&str] = &["Helvetica Neue", "Segoe UI", "Inter", "Noto Sans", "Open Sans", "Roboto", "Ubuntu", "Cantarell", "Liberation Sans", "DejaVu Sans", "Arial"];
const KO: &[&str] = &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic", "UnDotum"];
const JA: &[&str] = &["Hiragino Sans", "Yu Gothic UI", "Yu Gothic", "Meiryo", "Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAGothic", "TakaoGothic"];
const ZH: &[&str] = &["PingFang SC", "Hiragino Sans GB", "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei"];
const WEIGHT: ttf_parser::Tag = ttf_parser::Tag::from_bytes(b"wght");

struct Entry {
    data: &'static [u8],
    index: u32,
    family: String,
    weight: u16,
    /// A font that holds every weight between these two.
    range: Option<(f32, f32)>,
}

struct Loaded {
    font: Font,
    face: Face<'static>,
}

/// Every upright font. Files are mapped, not read, and stay mapped while the process runs.
static INDEX: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut out = vec![];
    let mut folders: Vec<PathBuf> = FOLDERS.iter().map(PathBuf::from).collect();
    while let Some(dir) = folders.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link may lead back up, so only real folders are walked.
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if !path.starts_with(DOWNLOADED) || path.to_string_lossy().contains("Font") {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|e| ["ttf", "ttc", "otf", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
                add(&path, &mut out);
            }
        }
    }
    out.sort_by(|a, b| (&a.family, a.weight, a.index).cmp(&(&b.family, b.weight, b.index)));
    out
});

fn add(path: &Path, out: &mut Vec<Entry>) {
    let Ok(file) = std::fs::File::open(path) else { return };
    // SAFETY: the system replaces its fonts as whole files and never writes into one.
    let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { return };
    let data: &'static [u8] = Box::leak(Box::new(map));
    for index in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1).min(64) {
        let Ok(face) = Face::parse(data, index) else { continue };
        if face.is_italic() || face.is_oblique() || face.width() != ttf_parser::Width::Normal || !face.is_outline_embedding_allowed() {
            continue;
        }
        let read = |n: ttf_parser::name::Name| n.to_string().or_else(|| String::from_utf8(n.name.to_vec()).ok()).filter(|s| s.is_ascii());
        let name = |id| face.names().into_iter().filter(|n| n.name_id == id).find_map(read);
        let Some(family) = name(name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(name_id::FAMILY)) else { continue };
        let range = face.variation_axes().into_iter().find(|a| a.tag == WEIGHT).map(|a| (a.min_value, a.max_value));
        out.push(Entry { data, index, family, weight: face.weight().to_number(), range });
    }
}

fn families(lang: &str, c: char) -> impl Iterator<Item = &'static str> {
    // The digits of the Korean and Chinese fonts of macOS differ in width, and numbers under each other would not line up.
    let order: [&[&str]; 4] = match lang {
        "ko" if !c.is_ascii() => [KO, LATIN, JA, ZH],
        "ja" if !c.is_ascii() => [JA, LATIN, KO, ZH],
        "zh-Hans" if !c.is_ascii() => [ZH, LATIN, JA, KO],
        _ => [LATIN, KO, JA, ZH],
    };
    order.into_iter().flatten().copied()
}

fn load(entry: &Entry, weight: u16) -> Option<&'static Loaded> {
    type Key = (usize, u32, u16);
    static LOADED: LazyLock<Mutex<HashMap<Key, Option<&'static Loaded>>>> = LazyLock::new(Mutex::default);
    let key = (entry.data.as_ptr() as usize, entry.index, if entry.range.is_some() { weight } else { 0 });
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
    let near = |family: &str| INDEX.iter().filter(|e| e.family == family).min_by_key(|e| if e.range.is_some() { 0 } else { e.weight.abs_diff(weight) }).and_then(|e| load(e, weight));
    families(lang, c).filter_map(near).find_map(has).or_else(|| INDEX.iter().filter(|e| !e.family.starts_with('.') && e.family != "LastResort").find_map(|e| has(load(e, weight)?)))
}

/// Letters that take no room.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// Font, glyph, and how far it moves the pen at size 1.
type Letter = (&'static Loaded, u16, f32);

fn letter(lang: &str, weight: u16, c: char) -> Option<Letter> {
    type Known = HashMap<(String, u16, char), Option<Letter>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    *lock(&KNOWN).entry((lang.into(), weight, c)).or_insert_with(|| {
        let (from, id) = find(lang, weight, if c.is_whitespace() { ' ' } else { c })?;
        Some((from, id, f32::from(from.face.glyph_hor_advance(ttf_parser::GlyphId(id))?) / f32::from(from.face.units_per_em()).max(1.0)))
    })
}

/// Text cut where the font changes, each piece ready to draw, with its width at size 1.
pub struct Run {
    pub font: Font,
    pub glyphs: Vec<KrillaGlyph>,
    pub width: f32,
}

pub fn runs(lang: &str, weight: u16, text: &str) -> Vec<Run> {
    let mut out: Vec<(*const Loaded, Run)> = vec![];
    for (at, c) in text.char_indices().filter(|(_, c)| !unseen(*c)) {
        let Some((from, id, wide)) = letter(lang, weight, c) else { continue };
        let glyph = KrillaGlyph::new(GlyphId::new(id.into()), wide, 0.0, 0.0, 0.0, at..at + c.len_utf8(), None);
        match out.last_mut() {
            Some((last, run)) if std::ptr::eq(*last, from) => {
                run.glyphs.push(glyph);
                run.width += wide;
            }
            _ => out.push((from, Run { font: from.font.clone(), glyphs: vec![glyph], width: wide })),
        }
    }
    out.into_iter().map(|(_, run)| run).collect()
}

pub fn width(lang: &str, weight: u16, size: f32, text: &str) -> f32 {
    // Without any font the preview still needs a guess to break its lines by.
    let guess = |c: char| if c.is_ascii() { 0.55 } else { 1.0 };
    size * text.chars().filter(|c| !unseen(*c)).map(|c| letter(lang, weight, c).map_or_else(|| guess(c), |l| l.2)).sum::<f32>()
}

/// Whether every letter can be drawn. Signs and pictures may be left out, words may not.
pub fn draws(lang: &str, weight: u16, text: &str) -> bool {
    !INDEX.is_empty() && text.chars().filter(|c| c.is_alphabetic()).all(|c| letter(lang, weight, c).is_some())
}
