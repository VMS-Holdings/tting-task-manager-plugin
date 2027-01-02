//! How amounts, months and counts are written in the texts the server makes itself: cards, reports and the sample.
use crate::read;
use chrono::Datelike;
use plugin_kit::Env;

pub struct Say<'a> {
    pub env: &'a Env,
    pub lang: &'a str,
}

const MONTHS: [(&str, &str); 4] = [
    ("en", "January February March April May June July August September October November December"),
    ("es", "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre"),
    ("fr", "janvier février mars avril mai juin juillet août septembre octobre novembre décembre"),
    ("pt-BR", "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro"),
];

impl<'a> Say<'a> {
    /// In the language of the screen.
    pub fn of(env: &'a Env) -> Self {
        Say { env, lang: &env.lang }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(self.lang, key, vars)
    }

    pub fn n(&self, n: i64) -> String {
        let gap = match self.lang {
            "es" | "pt-BR" => '.',
            "fr" => '\u{202f}',
            _ => ',',
        };
        let digits = n.unsigned_abs().to_string();
        let mut out = String::from(if n < 0 { "-" } else { "" });
        for (i, d) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(gap);
            }
            out.push(d);
        }
        out
    }

    pub fn won(&self, n: i64) -> String {
        self.t("unit.won", &[("n", self.n(n))])
    }

    pub fn month(&self, month: &str) -> String {
        let (d, _) = read::ends(month);
        let (y, m) = (d.year(), d.month());
        match self.lang {
            "ko" => format!("{y}년 {m}월"),
            "ja" | "zh-Hans" => format!("{y}年{m}月"),
            lang => {
                let names = MONTHS.iter().find(|(l, _)| *l == lang).unwrap_or(&MONTHS[0]).1;
                let name = names.split(' ').nth(m as usize - 1).unwrap_or_default();
                if matches!(lang, "es" | "pt-BR") { format!("{name} de {y}") } else { format!("{name} {y}") }
            }
        }
    }

    /// The value of a figure as it reads in a sentence.
    pub fn figure(&self, unit: &str, value: Option<i64>) -> String {
        let Some(n) = value else { return self.t("unit.none", &[]) };
        match unit {
            "won" => self.won(n),
            "minutes" => {
                let tenths = (n * 10 + if n < 0 { -30 } else { 30 }) / 60;
                let dot = if matches!(self.lang, "es" | "fr" | "pt-BR") { "," } else { "." };
                let hours = if tenths % 10 == 0 { self.n(tenths / 10) } else { format!("{}{dot}{}", self.n(tenths / 10), (tenths % 10).abs()) };
                self.t("unit.hours", &[("n", hours)])
            }
            "signs" => self.t("unit.times", &[("n", self.n(n))]),
            _ => self.t(&format!("unit.{unit}"), &[("n", self.n(n))]),
        }
    }
}
