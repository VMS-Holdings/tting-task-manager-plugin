//! The things every store has, in the seven languages: what makes two names the same thing, and which aisle a name points to.
use crate::text::Texts;
use std::collections::HashMap;

pub const OTHER: &str = "other";
pub const AISLES: [&str; 14] =
    ["produce", "chilled", "meat", "dairy", "bakery", "grains", "pantry", "snacks", "drinks", "household", "care", "pet", "frozen", OTHER];

pub struct Good {
    pub aisle: &'static str,
    pub key: String,
    /// The first is the name shown, the rest are other words for it.
    pub words: Vec<String>,
}

#[derive(Default)]
pub struct Goods {
    same: HashMap<String, String>,
    by_lang: HashMap<&'static str, Vec<Good>>,
}

/// Lower case, letters and digits only. A name with neither stays as it is.
pub fn squash(name: &str) -> String {
    let low = name.trim().to_lowercase();
    let kept: String = low.chars().filter(|c| c.is_alphanumeric()).collect();
    if kept.is_empty() { low } else { kept }
}

fn words(name: &str) -> Vec<String> {
    name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// `a=1|b=2` as pairs.
pub fn pairs(text: &str) -> Vec<(String, String)> {
    text.split('|').filter_map(|p| p.split_once('=')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).collect()
}

impl Goods {
    /// Other words of all languages go in one table in a fixed order, so a key does not change with the language of the app.
    pub fn load(texts: &Texts) -> Self {
        let mut goods = Goods::default();
        for lang in crate::LANGS {
            let mut list = vec![];
            for aisle in AISLES {
                let line = texts.raw(lang, &format!("goods.{aisle}")).unwrap_or_default();
                for one in line.split('|') {
                    let names: Vec<String> = one.split('=').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
                    let Some(first) = names.first().map(|n| squash(n)) else { continue };
                    let key = goods.same.get(&first).cloned().unwrap_or(first);
                    for n in &names {
                        goods.same.entry(squash(n)).or_insert_with(|| key.clone());
                    }
                    list.push(Good { aisle, key, words: names });
                }
            }
            goods.by_lang.insert(lang, list);
        }
        goods
    }

    pub fn key(&self, name: &str) -> String {
        let k = squash(name);
        self.same.get(&k).cloned().unwrap_or(k)
    }

    pub fn of(&self, lang: &str) -> &[Good] {
        self.by_lang.get(lang).map_or(&[], Vec::as_slice)
    }

    /// The aisle of the good that is this very thing.
    pub fn exact(&self, lang: &str, key: &str) -> Option<&'static str> {
        self.of(lang).iter().find(|g| g.key == key).map(|g| g.aisle)
    }

    /// The aisle of the longest good inside the name: at its end, or at its start in Spanish, French and Portuguese.
    pub fn inside(&self, lang: &str, name: &str) -> Option<&'static str> {
        let (flat, parts) = (squash(name), words(name));
        let hit = |word: &str| match lang {
            "es" | "fr" | "pt-BR" => parts.starts_with(&words(word)),
            "en" => parts.ends_with(&words(word)),
            _ => flat.ends_with(&squash(word)),
        };
        let mut best: Option<(usize, &'static str)> = None;
        for g in self.of(lang) {
            for w in &g.words {
                let long = squash(w).chars().count();
                if long > 1 && best.is_none_or(|(b, _)| long > b) && hit(w) {
                    best = Some((long, g.aisle));
                }
            }
        }
        best.map(|(_, aisle)| aisle)
    }
}

/// Sorts names the way a reader of `lang` looks them up, as far as the letters alone tell.
pub fn order(lang: &str, name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        match c {
            'ñ' if lang == "es" => out.push_str("n~"),
            'à'..='å' => out.push('a'),
            'ç' => out.push('c'),
            'è'..='ë' => out.push('e'),
            'ì'..='ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò'..='ö' => out.push('o'),
            'ù'..='ü' => out.push('u'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            // Katakana next to the same sound in hiragana.
            'ァ'..='ヶ' => out.push(char::from_u32(c as u32 - 0x60).unwrap_or(c)),
            _ => out.push(c),
        }
    }
    out
}
