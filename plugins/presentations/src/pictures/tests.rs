use super::*;
use image::{Rgb, RgbImage, Rgba};
use plugin_kit::unique;

struct Place(PathBuf, Connection);
impl Place {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("presentations-pictures-{}", unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = plugin_kit::db::open(&dir.join("t.db"), &[include_str!("../../migrations/0001_init.sql")]).unwrap();
        Place(dir, c)
    }
    fn folder(&self) -> PathBuf {
        folder(&self.0)
    }
    fn files(&self) -> usize {
        std::fs::read_dir(self.folder()).map_or(0, |d| d.count())
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bytes(p: impl Into<DynamicImage>, f: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(vec![]);
    p.into().write_to(&mut out, f).unwrap();
    out.into_inner()
}
fn unpack(url: &str) -> DynamicImage {
    image::load_from_memory(&STANDARD.decode(url.split_once(',').unwrap().1).unwrap()).unwrap()
}
fn why<T: std::fmt::Debug>(r: Out<T>) -> String {
    r.unwrap_err().1
}

#[test]
fn a_photo_becomes_smaller_and_a_jpeg() {
    let p = Place::new();
    let id = add_own(&p.1, &p.folder(), &bytes(RgbImage::from_pixel(4000, 1000, Rgb([200, 30, 30])), ImageFormat::Png), "  a   cup ").unwrap();
    let info = info(&p.1, &[id, 99, 0, id]).unwrap();
    assert_eq!(info.len(), 1);
    let i = &info[&id];
    assert_eq!((i.w, i.h, i.alt.as_str(), i.credit.as_str(), i.svg.as_str()), (1920, 480, "a cup", "", ""));
    assert!(i.file.ends_with(".jpg") && p.folder().join(&i.file).exists());
    let url = data_url(&p.1, &p.folder(), id, false).unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,"));
    assert_eq!((unpack(&url).width(), unpack(&data_url(&p.1, &p.folder(), id, true).unwrap()).width()), (1920, 480));
}

#[test]
fn a_clear_picture_stays_clear_without_a_dark_edge() {
    let p = Place::new();
    let half = RgbaImage::from_fn(2100, 90, |x, _| if x % 2 == 0 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 0, 0]) });
    let id = add_own(&p.1, &p.folder(), &bytes(half, ImageFormat::Png), "").unwrap();
    let url = data_url(&p.1, &p.folder(), id, true).unwrap();
    assert!(url.starts_with("data:image/png;base64,"));
    let small = unpack(&url).into_rgba8();
    let dot = small.get_pixel(240, 10);
    assert!(dot[3] > 80 && dot[3] < 180 && dot[0] > 240, "{dot:?}");
}

#[test]
fn a_photo_taken_sideways_is_set_upright() {
    let p = Place::new();
    let jpeg = bytes(RgbImage::from_pixel(60, 40, Rgb([9, 9, 9])), ImageFormat::Jpeg);
    let exif = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let turned = [&jpeg[..2], exif, &jpeg[2..]].concat();
    let id = add_own(&p.1, &p.folder(), &turned, "").unwrap();
    let i = &info(&p.1, &[id]).unwrap()[&id];
    assert_eq!((i.w, i.h), (40, 60));
}

#[test]
fn gif_and_webp_are_taken_and_others_say_why() {
    let p = Place::new();
    let dot = || RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]));
    let add = |b: &[u8]| add_own(&p.1, &p.folder(), b, "");
    assert!(add(&bytes(dot(), ImageFormat::Gif)).is_ok());
    assert!(add(&bytes(dot(), ImageFormat::WebP)).is_ok());
    let before = p.files();
    let png = bytes(dot(), ImageFormat::Png);
    assert_eq!(why(add(b"<svg></svg>")), "error.picture_type");
    assert_eq!(why(add(b"BM000000000000000000000000000000")), "error.picture_type");
    assert_eq!(why(add(&png[..png.len() / 2])), "error.picture_broken");
    assert_eq!(why(add(&vec![0; FILE_MAX + 1])), "error.picture_size");
    let mut huge = png.clone();
    huge[16..24].copy_from_slice(&[0, 0, 0x70, 0, 0, 0, 0x70, 0]);
    assert!(["error.picture_size", "error.picture_broken"].contains(&why(add(&huge)).as_str()));
    assert_eq!(p.files(), before);
}

#[test]
fn a_found_photo_names_its_maker() {
    let p = Place::new();
    let jpeg = bytes(RgbImage::new(30, 20), ImageFormat::Jpeg);
    let photo = Photo { title: "Cup".into(), author: "Kim".into(), license: "CC BY 2.0".into(), page: "https://x/y".into(), ..Photo::default() };
    let id = add_found(&p.1, &p.folder(), &jpeg, &photo).unwrap();
    assert_eq!(info(&p.1, &[id]).unwrap()[&id].credit, "Kim · CC BY 2.0");
    assert_eq!(credit("", "CC0"), "");
    assert_eq!(credit("Lee", "Public domain"), "Lee · Public domain");
    assert_eq!(credit("", "CC BY-SA 4.0"), "Wikimedia Commons · CC BY-SA 4.0");
}

#[test]
fn only_old_pictures_nobody_uses_are_swept() {
    let p = Place::new();
    let jpeg = bytes(RgbImage::new(30, 20), ImageFormat::Jpeg);
    let ids: Vec<i64> = (0..3).map(|_| add_own(&p.1, &p.folder(), &jpeg, "").unwrap()).collect();
    let stray = p.folder().join("stray.jpg");
    std::fs::write(&stray, "x").unwrap();
    let old = SystemTime::now() - DAY * 2;
    for f in std::fs::read_dir(p.folder()).unwrap().flatten() {
        std::fs::File::options().write(true).open(f.path()).unwrap().set_modified(old).unwrap();
    }
    p.1.execute("UPDATE pictures SET created = created - 200000000 WHERE id <> ?", [ids[2]]).unwrap();
    std::fs::write(p.folder().join("new.jpg"), "x").unwrap();
    assert_eq!(sweep(&p.1, &p.folder(), &[ids[0]]).unwrap(), 1);
    let left = info(&p.1, &ids).unwrap();
    assert!(left.contains_key(&ids[0]) && !left.contains_key(&ids[1]) && left.contains_key(&ids[2]));
    assert!(!stray.exists());
    assert_eq!(p.files(), 5);
    assert_eq!(why(data_url(&p.1, &p.folder(), ids[1], false)), "error.picture_gone");
}

const THREE: &str = "<rect width=\"9\" height=\"9\"/><circle r=\"4\"/><line x2=\"5\"/>";

#[test]
fn a_drawing_is_written_anew() {
    let svg = "Here it is: ```<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 400 300\" onload=\"x()\"><defs><path d=\"M0 0\"/></defs><style>a{}</style><script>x()</script><text>hi</text><image xlink:href=\"http://x/y\"/>
        <rect x=\"-5\" y=\"1.23456\" width=\"100%\" height=\"20px\" fill=\"accent\" onclick=\"x()\" class=\"a\" id=\"b\"/><g transform=\"translate(10, 20) rotate(5)\" opacity=\"2\"><circle r=\"4\" style=\"fill:#fefefe; stroke : none\"/><use href=\"#b\"/></g>
        <path d=\"M0 0 L10,10z\" stroke=\"#111\" stroke-linecap=\"round\"/><path d=\"M0 0 url(x)\"/><circle r=\"0\"/><g><text>x</text></g><polygon points=\"0,0 5,5 9,0\" fill=\"url(#grad)\"/></svg>```";
    let want = "<svg viewBox=\"0 0 400 300\"><g fill=\"ink\"><g><rect x=\"-5\" y=\"1.235\" width=\"400\" height=\"20\" fill=\"accent\"/><g opacity=\"1\" transform=\"translate(10, 20) rotate(5)\"><circle r=\"4\" fill=\"paper\" stroke=\"none\"/></g><path d=\"M0 0 L10,10z\" stroke=\"ink\" stroke-linecap=\"round\"/><polygon points=\"0,0 5,5 9,0\" fill=\"accent\"/></g></g></svg>";
    assert_eq!(drawing::clean(svg).unwrap(), want);
}

#[test]
fn a_drawing_of_another_size_is_fitted() {
    let out = drawing::clean(&format!("<svg viewBox=\"0 0 800 800\">{THREE}</svg>")).unwrap();
    assert!(out.contains("<g transform=\"translate(50 0) scale(0.375)\">"), "{out}");
}

#[test]
fn too_little_or_too_much_of_a_drawing() {
    assert!(drawing::clean("<svg><rect width=\"1\" height=\"1\"/><circle r=\"1\"/><text>a</text></svg>").is_none());
    assert!(drawing::clean("no drawing").is_none());
    assert!(drawing::clean("<svg><rect</svg>").is_none());
    let many = drawing::clean(&format!("<svg>{}</svg>", THREE.repeat(60))).unwrap();
    assert_eq!(many.matches("/>").count(), 80);
    let long = format!("<path d=\"M0 0{}\"/>", " L1 1".repeat(2000));
    let kept = drawing::clean(&format!("<svg>{}</svg>", long.repeat(10))).unwrap();
    assert!(kept.len() <= 40 * 1024);
    Document::parse(&kept).unwrap();
}
use roxmltree::Document;

#[test]
fn a_kept_drawing_has_names_for_colors_and_shows_real_ones() {
    let p = Place::new();
    let id = add_drawing(&p.1, &format!("<svg fill=\"rgb(47,91,216)\">{THREE}</svg>"), "a box", false).unwrap();
    let i = &info(&p.1, &[id]).unwrap()[&id];
    assert_eq!((i.w, i.h, i.file.as_str()), (400, 300, ""));
    assert!(i.svg.contains("<g fill=\"accent\">"), "{}", i.svg);
    let url = data_url(&p.1, &p.folder(), id, false).unwrap();
    let svg = String::from_utf8(STANDARD.decode(url.strip_prefix("data:image/svg+xml;base64,").unwrap()).unwrap()).unwrap();
    assert!(svg.contains("fill=\"#2F5BD8\"") && !svg.contains("\"accent\""));
    assert_eq!(why(add_drawing(&p.1, "<svg/>", "", false)), "error.drawing");
}
