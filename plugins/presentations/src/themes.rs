//! The twelve looks a deck can have.
use plugin_kit::serde_json::{Value, json};

pub struct Theme {
    pub id: &'static str,
    pub desk: &'static str,
    pub paper: &'static str,
    pub ink: &'static str,
    pub pale: &'static str,
    pub accent: &'static str,
    pub on_accent: &'static str,
    pub second: &'static str,
    pub third: &'static str,
    /// sans, serif, mono or heavy: the letters of titles.
    pub face: &'static str,
    pub round: f32,
}

macro_rules! theme {
    ($id:literal $desk:literal $paper:literal $ink:literal $pale:literal $accent:literal $on:literal $second:literal $third:literal $face:literal $round:literal) => {
        Theme { id: $id, desk: $desk, paper: $paper, ink: $ink, pale: $pale, accent: $accent, on_accent: $on, second: $second, third: $third, face: $face, round: $round }
    };
}

pub const THEMES: [Theme; 12] = [
    theme!("paper" "#EDEBE6" "#FFFFFF" "#1F2328" "#59606A" "#2F5BD8" "#FFFFFF" "#0E8A74" "#C2571A" "sans" 8.0),
    theme!("graphite" "#17191D" "#24272D" "#F3F4F6" "#B4BAC4" "#8FB0FF" "#12151C" "#6FD3B5" "#F2B36B" "sans" 8.0),
    theme!("peach" "#F6DDCF" "#FFF8F3" "#3A2620" "#75594E" "#B8472A" "#FFFFFF" "#8A5A00" "#7A4B8F" "serif" 14.0),
    theme!("harbor" "#C9DCE8" "#F7FBFE" "#122B3C" "#4C6475" "#0F6A99" "#FFFFFF" "#B04A3A" "#3C7A3F" "sans" 4.0),
    theme!("forest" "#DCE5DB" "#F8FAF5" "#1D2B22" "#53635A" "#2B6E4A" "#FFFFFF" "#A85B12" "#2C6A91" "serif" 4.0),
    theme!("midnight" "#0A1024" "#131B38" "#EEF2FF" "#AAB4D6" "#7CC4FF" "#0D1430" "#FFD166" "#F28FB1" "sans" 14.0),
    theme!("ember" "#120D14" "#1E1522" "#F8EEF3" "#C4B0BF" "#FF7FA8" "#1E1522" "#FFB26B" "#B79CFF" "mono" 0.0),
    theme!("lavender" "#E1DCF1" "#FCFBFF" "#2A2342" "#645C7E" "#6246B5" "#FFFFFF" "#B23A77" "#1F7A7A" "sans" 20.0),
    theme!("mono" "#E4E4E4" "#FFFFFF" "#111111" "#5A5A5A" "#111111" "#FFFFFF" "#6B6B6B" "#8A8A8A" "sans" 0.0),
    theme!("blackboard" "#1C2B26" "#263A33" "#F4F1E4" "#BCC9BF" "#F2D16B" "#1C2B26" "#9BD3E8" "#F0A58F" "serif" 2.0),
    theme!("sand" "#D9CDB8" "#FBF7EE" "#322A1C" "#6A5E49" "#8A5A14" "#FFFFFF" "#3B6B5E" "#9C3F3F" "serif" 0.0),
    theme!("signal" "#FFD84D" "#FFFFFF" "#1A1A1A" "#555555" "#C8102E" "#FFFFFF" "#1D4E9E" "#2A7A3B" "heavy" 0.0),
];

pub fn theme(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

impl Theme {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "desk": self.desk, "paper": self.paper, "ink": self.ink, "pale": self.pale, "accent": self.accent, "on_accent": self.on_accent,
            "second": self.second, "third": self.third, "face": self.face, "round": self.round })
    }
}
