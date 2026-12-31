//! The colors of one slide: the theme's, or ones that can be seen on the background the person chose.
use crate::model::Ground;
use crate::themes::Theme;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

pub const BLACK: Rgb = Rgb(0, 0, 0);
pub const WHITE: Rgb = Rgb(255, 255, 255);

pub fn parse(hex: &str) -> Option<Rgb> {
    let n = hex.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok())?;
    Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// `share` of `top` laid over `under`.
pub fn mix(top: Rgb, under: Rgb, share: f32) -> Rgb {
    let one = |a: u8, b: u8| (f32::from(a) * share + f32::from(b) * (1.0 - share)).round() as u8;
    Rgb(one(top.0, under.0), one(top.1, under.1), one(top.2, under.2))
}

fn light(c: Rgb) -> f32 {
    let one = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * one(c.0) + 0.7152 * one(c.1) + 0.0722 * one(c.2)
}

/// The contrast ratio of WCAG, 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The one of `choices` that is seen best.
pub fn best(on: Rgb, choices: &[Rgb]) -> Rgb {
    choices.iter().copied().max_by(|a, b| contrast(*a, on).total_cmp(&contrast(*b, on))).unwrap_or(BLACK)
}

#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub paper: Rgb,
    pub card: Rgb,
    pub ink: Rgb,
    pub pale: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub second: Rgb,
    pub third: Rgb,
}

impl Tone {
    pub fn of(theme: &Theme) -> Tone {
        let c = |hex| parse(hex).unwrap_or(BLACK);
        Tone { paper: c(theme.paper), card: c(theme.desk), ink: c(theme.ink), pale: c(theme.pale), accent: c(theme.accent), on_accent: c(theme.on_accent), second: c(theme.second), third: c(theme.third) }
    }

    /// A color by its number in a `Run`.
    pub fn nth(&self, n: u8) -> Option<Rgb> {
        Some(match n {
            1 => self.ink,
            2 => self.pale,
            3 => self.accent,
            4 => self.second,
            5 => self.third,
            _ => return None,
        })
    }

    /// The same theme on another paper.
    pub fn on(self, paper: Rgb) -> Tone {
        let mut ink = best(paper, &[self.ink, self.paper]);
        if contrast(ink, paper) < 7.0 {
            ink = best(paper, &[BLACK, WHITE]);
        }
        let seen = |c: Rgb| if contrast(c, paper) >= 3.0 { c } else { mix(ink, c, 0.75) };
        let accent = seen(self.accent);
        let pale = (0..5).map(|i| mix(ink, paper, 0.72 + 0.07 * i as f32)).find(|c| contrast(*c, paper) >= 4.5).unwrap_or(ink);
        Tone { paper, card: mix(ink, paper, 0.09), ink, pale, accent, on_accent: best(accent, &[self.on_accent, paper, BLACK, WHITE]), second: seen(self.second), third: seen(self.third) }
    }

    pub fn grounded(self, ground: &Ground) -> Tone {
        let chosen = ground.color.parse().ok().and_then(|n| self.nth(n)).or_else(|| parse(&ground.color));
        match chosen {
            Some(paper) => self.on(paper),
            None => self,
        }
    }

    /// The name a drawing gives a color.
    pub fn named(&self, name: &str) -> Option<Rgb> {
        Some(match name {
            "desk" => self.card,
            "paper" => self.paper,
            "ink" => self.ink,
            "pale" => self.pale,
            "accent" => self.accent,
            "on_accent" => self.on_accent,
            "second" => self.second,
            "third" => self.third,
            _ => return None,
        })
    }
}
