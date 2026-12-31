//! One page for each slide, with letters that can be copied and links that can be pressed.
use super::{Files, Order, together};
use crate::paint;
use crate::scene::Scene;
use crate::scene::shape::{Line, Shape, Words};
use krilla::Document;
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::geom::{Rect, Size};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla_svg::{SurfaceExt, SvgSettings};
use plugin_kit::rpc::{Out, user};

/// Points for a pixel: a slide is 13.33 inches wide.
const POINT: f32 = 0.75;

pub fn make(order: &Order, scenes: &[Scene], files: &Files) -> Out<Vec<u8>> {
    let broken = || user("error.export_failed");
    let trees = together(scenes.len(), order.done, &|i| files.tree(&paint::svg(&scenes[i])))?;
    let mut document = Document::new();
    let mut about = Metadata::new().language(order.deck.look.lang.clone());
    if !order.deck.title.is_empty() {
        about = about.title(order.deck.title.clone());
    }
    document.set_metadata(about);
    for (scene, tree) in scenes.iter().zip(&trees) {
        let (w, h) = (scene.w * POINT, scene.h * POINT);
        let size = Size::from_wh(w, h).ok_or_else(broken)?;
        let mut page = document.start_page_with(PageSettings::from_wh(w, h).ok_or_else(broken)?);
        let mut surface = page.surface();
        surface.draw_svg(tree, size, SvgSettings::default()).ok_or_else(broken)?;
        surface.finish();
        for (area, address) in links(scene) {
            let target = Target::Action(Action::Link(LinkAction::new(address)));
            page.add_annotation(Annotation::new_link(LinkAnnotation::new(area, target), None));
        }
        page.finish();
    }
    document.finish().map_err(|e| {
        eprintln!("export: {e:?}");
        broken()
    })
}

/// Only addresses that open a page or a letter; anything else in a file is a trap.
pub fn opens(address: &str) -> bool {
    let start = address.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|s| start.starts_with(s))
}

fn links(scene: &Scene) -> Vec<(Rect, String)> {
    let mut out = vec![];
    let mut of = |words: &Words| {
        for Line { y, pieces, .. } in words.paras.iter().flat_map(|p| &p.lines) {
            for p in pieces.iter().filter(|p| opens(&p.link)) {
                let area = Rect::from_ltrb(p.x * POINT, (y - words.size) * POINT, (p.x + p.w.max(1.0)) * POINT, (y + words.size * 0.3) * POINT);
                out.extend(area.map(|a| (a, p.link.trim().to_string())));
            }
        }
    };
    for shape in &scene.shapes {
        match shape {
            Shape::Words(w) => of(w),
            Shape::Table(t) => t.cells.iter().flatten().for_each(|(_, w)| of(w)),
            _ => {}
        }
    }
    out
}
