//! Where everything on a slide stands: the one calculation behind the screen, the small pictures, the widget and every file.
mod blocks;
mod charts;
mod groups;
mod icons;
pub mod numbers;
mod page;
pub mod shape;
#[cfg(test)]
pub mod tests;
mod text;
pub mod tone;

use crate::model::{Look, Slide};
use plugin_kit::serde_json::{Value, json};
use shape::{Shape, Spot};
use std::collections::HashMap;

/// What a slide needs to know of a picture to draw it.
#[derive(Clone, Debug, Default)]
pub struct PicInfo {
    pub w: u32,
    pub h: u32,
    /// The name of the photo's file in the folder of the pictures.
    pub file: String,
    /// The drawing itself, with the names of the theme's colors in it. Empty for a photo.
    pub svg: String,
    /// The line under a found photo, empty when none is needed.
    pub credit: String,
    pub alt: String,
}
pub type Pics = HashMap<i64, PicInfo>;

/// Where the slide stands in its deck.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Its number among the slides that are not hidden, from 1. 0 for a hidden one.
    pub no: usize,
    pub first: bool,
    pub last: bool,
}

/// `Edit` keeps a line for everything empty, so that it can be pressed. `Show` gives that room to the words, and `File` opens every fold too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Edit,
    Show,
    File,
}

pub struct Scene {
    pub w: f32,
    pub h: f32,
    /// 1.0 to 0.6, by how much the words were made smaller to fit.
    pub scale: f32,
    /// Even at 0.6 the words do not fit.
    pub over: bool,
    /// Everything to draw, from the back to the front.
    pub shapes: Vec<Shape>,
    /// What can be pressed.
    pub spots: Vec<Spot>,
    /// Pictures the slide names that are not there any more.
    pub missing: Vec<i64>,
    /// Stands before every id in the SVG.
    pub key: String,
}

pub fn lay(slide: &Slide, look: &Look, place: Place, pics: &Pics, mode: Mode) -> Scene {
    page::Pen::new(slide, look, pics, mode).page(place)
}

impl Scene {
    pub fn svg(&self) -> String {
        crate::paint::svg(self)
    }
    pub fn json(&self) -> Value {
        let parts: Vec<Value> = self.spots.iter().map(Spot::json).collect();
        json!({ "w": self.w, "h": self.h, "scale": self.scale, "over": self.over, "svg": self.svg(), "parts": parts, "missing": self.missing })
    }
}
