//! The computer's own fonts: which one has a letter, and a text turned into glyphs with their widths.
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use plugin_kit::rpc::lock;
use rustybuzz::ttf_parser::{self, name_id};
use rustybuzz::{Direction, Face, UnicodeBuffer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use unicode_segmentation::UnicodeSegmentation;

#[cfg(target_os = "macos")]
const FOLDERS: [&str; 3] = ["/System/Library/Fonts", "/Library/Fonts", DOWNLOADED];
#[cfg(target_os = "windows")]
const FOLDERS: [&str; 1] = ["C:\\Windows\\Fonts"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FOLDERS: [&str; 2] = ["/usr/share/fonts", "/usr/local/share/fonts"];

/// Where macOS keeps everything it downloads later; only its font folders are looked into.
const DOWNLOADED: &str = "/System/Library/AssetsV2";

const LATIN: &[&str] = &["Helvetica Neue", "Segoe UI", "Inter", "Noto Sans", "Open Sans", "Roboto", "Ubuntu", "Cantarell", "Liberation Sans", "DejaVu Sans", "Arial"];
const KO: &[&str] = &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic", "NanumBarunGothic", "UnDotum"];
const JA: &[&str] = &["Hiragino Sans", "Yu Gothic UI", "Yu Gothic", "Meiryo", "Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAGothic", "TakaoGothic", "VL Gothic"];
const ZH: &[&str] = &["PingFang SC", "Hiragino Sans GB", "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback"];
const HI: &[&str] = &["Kohinoor Devanagari", "Nirmala UI", "Noto Sans Devanagari", "Devanagari Sangam MN", "Mangal", "Lohit Devanagari"];
const SIGNS: &[&str] = &["Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", "Arial Unicode MS", "Apple Symbols", "Segoe UI Symbol", "Noto Sans Symbols2"];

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

/// Every upright font of the computer. Files are mapped, not read, and stay mapped while the process runs.
static INDEX: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut folders: Vec<PathBuf> = FOLDERS.iter().map(PathBuf::from).collect();
    while let Some(dir) = folders.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link may lead back up; only real folders are walked, while a linked file is still a font.
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if !path.starts_with(DOWNLOADED) || path.to_string_lossy().contains("Font") {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|e| ["ttf", "ttc", "otf", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
                add(&path, &mut out);
            }
        }
    }
    // The same order on every run, whatever order the folder gives.
    out.sort_by(|a, b| (&a.family, a.weight, a.index).cmp(&(&b.family, b.weight, b.index)));
    out
});

fn add(path: &std::path::Path, out: &mut Vec<Entry>) {
    let Ok(file) = std::fs::File::open(path) else { return };
    // SAFETY: a system font is replaced as a whole file by the system, never written in place.
    let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { return };
    let data: &'static [u8] = Box::leak(Box::new(map));
    for index in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1) {
        let Ok(face) = ttf_parser::Face::parse(data, index) else { continue };
        if face.is_italic() || face.is_oblique() || face.width() != ttf_parser::Width::Normal || !face.is_outline_embedding_allowed() {
            continue;
        }
        // Old Mac names are not Unicode; the English ones are plain ASCII.
        let read = |n: ttf_parser::name::Name| n.to_string().or_else(|| String::from_utf8(n.name.to_vec()).ok()).filter(|s| s.is_ascii());
        let name = |id| face.names().into_iter().filter(|n| n.name_id == id).find_map(read);
        let Some(family) = name(name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(name_id::FAMILY)) else { continue };
        let range = face.variation_axes().into_iter().find(|a| a.tag == WEIGHT).map(|a| (a.min_value, a.max_value));
        out.push(Entry { data, index, family, weight: face.weight().to_number(), range });
    }
}

fn families(lang: &str) -> impl Iterator<Item = &'static str> {
    let own = match lang.split('-').next().unwrap_or_default() {
        "ko" => KO,
        "ja" => JA,
        "zh" => ZH,
        "hi" => HI,
        _ => LATIN,
    };
    [own, LATIN, KO, JA, ZH, HI, SIGNS].into_iter().flatten().copied()
}

/// The nearest weight the way a browser picks it: a light text looks for lighter ones first, a bold text for bolder ones.
fn distance(have: u16, want: u16) -> u16 {
    let wrong_way = if want < 400 { have > want } else if want > 500 { have < want } else { have < want || have > 500 };
    have.abs_diff(want) + if wrong_way { 1000 } else { 0 }
}

fn load(entry: &Entry, weight: u16) -> Option<&'static Loaded> {
    type Key = (usize, u32, u16);
    static LOADED: LazyLock<Mutex<HashMap<Key, Option<&'static Loaded>>>> = LazyLock::new(Mutex::default);
    let key = (entry.data.as_ptr() as usize, entry.index, if entry.range.is_some() { weight } else { 0 });
    *lock(&LOADED).entry(key).or_insert_with(|| {
        let mut face = Face::from_slice(entry.data, entry.index)?;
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

/// Whether the font can draw every part of a letter. Some fonts name a letter and keep its shape where only the system finds it.
fn draws(from: &Loaded, letter: &str) -> bool {
    letter.chars().filter(|c| !unseen(*c)).all(|c| {
        let drawn = |g| from.face.glyph_bounding_box(g).is_some() || from.face.glyph_raster_image(g, u16::MAX).is_some() || from.face.is_color_glyph(g);
        from.face.glyph_index(c).filter(|g| g.0 != 0).is_some_and(|g| c.is_whitespace() || drawn(g))
    })
}

fn find(lang: &str, weight: u16, letter: &str) -> Option<&'static Loaded> {
    let of_family = |family: &str| {
        let near = INDEX.iter().filter(|e| e.family == family).min_by_key(|e| if e.range.is_some() { 0 } else { distance(e.weight, weight) })?;
        load(near, weight)
    };
    let named = families(lang).filter_map(of_family).find(|l| draws(l, letter));
    named.or_else(|| INDEX.iter().filter(|e| !e.family.starts_with('.') && e.family != "LastResort").filter_map(|e| load(e, weight)).find(|l| draws(l, letter)))
}

fn font_of(lang: &str, weight: u16, letter: &str) -> Option<&'static Loaded> {
    type Known = HashMap<(String, u16, String), Option<&'static Loaded>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (lang.to_string(), weight, letter.to_string());
    if let Some(known) = lock(&KNOWN).get(&key) {
        return *known;
    }
    // The narrow spaces of French are missing in many fonts that have the plain one.
    let found = find(lang, weight, if letter.chars().all(char::is_whitespace) { " " } else { letter });
    lock(&KNOWN).insert(key, found);
    found
}

/// Letters that take no room and are drawn by no font.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{e0020}'..='\u{e007f}')
}

/// Letters whose shapes depend on their neighbours have to be shaped apart from others, block by block.
fn block(letter: &str) -> u32 {
    letter.chars().next().map(u32::from).filter(|c| matches!(c, 0x590..=0x109f | 0x1780..=0x18af)).map_or(0, |c| c >> 7)
}

/// A piece of a text in one font, ready to draw, with its width at size 1.
pub struct Run {
    pub font: Font,
    pub glyphs: Vec<KrillaGlyph>,
    pub width: f32,
}

/// None when a letter of the text is in no font of this computer.
pub fn runs(lang: &str, weight: u16, text: &str) -> Option<Vec<Run>> {
    let mut cut: Vec<(&'static Loaded, u32, std::ops::Range<usize>)> = vec![];
    for (at, letter) in text.grapheme_indices(true).filter(|(_, l)| !l.chars().all(unseen)) {
        let (end, space) = (at + letter.len(), letter.chars().all(char::is_whitespace));
        if let Some((from, was, range)) = cut.last_mut()
            && range.end == at
            && ((space && draws(from, " ")) || (*was == block(letter) && font_of(lang, weight, letter).is_some_and(|f| std::ptr::eq(f, *from))))
        {
            range.end = end;
            continue;
        }
        cut.push((font_of(lang, weight, letter)?, block(letter), at..end));
    }
    Some(cut.into_iter().map(|(from, _, range)| shape(from, text, range)).collect())
}

fn shape(from: &Loaded, text: &str, range: std::ops::Range<usize>) -> Run {
    let mut buffer = UnicodeBuffer::new();
    for (at, c) in text[range.clone()].char_indices().filter(|(_, c)| !c.is_control()) {
        buffer.add(if c.is_whitespace() && c != ' ' && from.face.glyph_index(c).is_none() { ' ' } else { c }, (range.start + at) as u32);
    }
    buffer.guess_segment_properties();
    let backwards = buffer.direction() == Direction::RightToLeft;
    let shaped = rustybuzz::shape(&from.face, &[], buffer);
    let em = from.face.units_per_em() as f32;
    let mut starts: Vec<usize> = shaped.glyph_infos().iter().map(|i| i.cluster as usize).collect();
    let clusters = starts.clone();
    starts.sort_unstable();
    starts.dedup();
    let end_of = |start: usize| starts.get(starts.partition_point(|s| *s <= start)).copied().unwrap_or(range.end);
    let glyph = |((info, at), start): ((&rustybuzz::GlyphInfo, &rustybuzz::GlyphPosition), &usize)| {
        KrillaGlyph::new(GlyphId::new(info.glyph_id), at.x_advance as f32 / em, at.x_offset as f32 / em, at.y_offset as f32 / em, at.y_advance as f32 / em, *start..end_of(*start), None)
    };
    debug_assert!(backwards || clusters.is_sorted());
    let width = shaped.glyph_positions().iter().map(|p| p.x_advance as f32 / em).sum();
    Run { font: from.font.clone(), glyphs: shaped.glyph_infos().iter().zip(shaped.glyph_positions()).zip(&clusters).map(glyph).collect(), width }
}

/// The width at size 1.
pub fn width(lang: &str, weight: u16, text: &str) -> Option<f32> {
    Some(runs(lang, weight, text)?.iter().map(|r| r.width).sum())
}

pub fn any() -> bool {
    !INDEX.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_weight_is_picked_like_a_browser() {
        let pick = |want: u16, have: &[u16]| have.iter().copied().min_by_key(|h| distance(*h, want)).unwrap();
        assert_eq!((pick(600, &[400, 500, 700]), pick(300, &[200, 400]), pick(400, &[300, 500]), pick(600, &[300, 400])), (700, 200, 500, 400));
    }

    #[test]
    fn unseen_letters_take_no_room() {
        if any() {
            assert_eq!(width("ko", 400, "\u{200b}\u{fe0f}\n"), Some(0.0));
            assert!(width("fr", 400, "a\u{202f}b") > width("fr", 400, "ab"));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn letters_of_every_language_are_drawn() {
        for lang in ["ko", "en", "ja", "zh-Hans", "es", "fr", "pt-BR", "de", "it", "id", "vi", "hi"] {
            for (text, letters) in [("가힣直骨海語语のカ漢简€₩￥é½ñãßệ", 20), ("हिन्दी", 0), ("😀👩‍🍳🇰🇷❤️", 0)] {
                let runs = runs(lang, 700, text).unwrap_or_else(|| panic!("{lang} {text}"));
                let glyphs: Vec<_> = runs.iter().flat_map(|r| &r.glyphs).collect();
                assert!(glyphs.iter().all(|g| g.glyph_id.to_u32() != 0), "{lang} {text}");
                assert!(letters == 0 || glyphs.len() == letters, "{lang} {}", glyphs.len());
            }
        }
        assert_eq!(runs("ko", 400, "\u{10fffd}").map(|r| r.len()), None);
        // Japanese and Chinese do not share the shape of this character.
        let font = |lang: &str| font_of(lang, 400, "直").map(|l| l as *const Loaded);
        assert_ne!(font("ja"), font("zh-Hans"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hindi_letters_join() {
        // The vowel sign is drawn before its letter, and न्द is one shape or two, never three with a mark.
        let runs = runs("hi", 400, "हिन्दी").unwrap();
        assert!(runs.len() == 1 && runs[0].glyphs.len() < 6, "{}", runs[0].glyphs.len());
        assert_eq!(super::runs("hi", 400, "AI हिन्दी 7").unwrap().iter().map(|r| r.glyphs.len()).sum::<usize>(), runs[0].glyphs.len() + 5);
    }
}
