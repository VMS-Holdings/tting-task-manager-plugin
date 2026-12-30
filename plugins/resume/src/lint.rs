//! Thirteen checks of the sentences of one entry, by rules alone. They tell, and never keep anything from being saved.
use crate::doc::{Doc, Entry, is_cjk};
use crate::words::words;
use crate::{dates, rich};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The sections whose sentences are checked.
pub const CHECKED: [&str; 4] = ["experience", "projects", "involvement", "military"];

#[derive(Default)]
struct Found {
    bad: Vec<Value>,
    /// The checks that found nothing.
    kept: Vec<&'static str>,
}

impl Found {
    fn add(&mut self, key: &'static str, n: Vec<usize>, words: Vec<String>) {
        if n.is_empty() {
            self.kept.push(key);
            return;
        }
        let mut seen: Vec<String> = vec![];
        for w in words {
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
        let mut row = json!({ "key": key, "n": n });
        if !seen.is_empty() {
            row["words"] = json!(seen);
        }
        self.bad.push(row);
    }

    /// Each sentence and the words caught in it.
    fn caught(&mut self, key: &'static str, did: &[String], find: impl Fn(&str) -> Vec<String>) {
        let hits: Vec<(usize, Vec<String>)> = did.iter().enumerate().map(|(i, d)| (i, find(d))).filter(|h| !h.1.is_empty()).collect();
        self.add(key, hits.iter().map(|h| h.0).collect(), hits.into_iter().flat_map(|h| h.1).collect());
    }
}

/// How the words of a language stand in a sentence.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    /// Between spaces.
    Both,
    /// Something may be stuck to the end: a particle.
    Front,
    /// Nothing parts the words.
    None,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '\''
}

/// Where `word` stands in `text`, both in lower case.
fn stands(text: &str, word: &str, edge: Edge) -> Option<usize> {
    text.match_indices(word).map(|(i, _)| i).find(|i| {
        let front = edge == Edge::None || !text[..*i].ends_with(is_word);
        let back = edge != Edge::Both || !text[i + word.len()..].starts_with(is_word);
        front && back
    })
}

fn low(s: &str) -> String {
    s.to_lowercase().replace('’', "'")
}

fn trim_mark(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphanumeric())
}

fn first_word(s: &str, cjk_without_spaces: bool) -> String {
    let s = trim_mark(s);
    if cjk_without_spaces { s.chars().take(2).collect() } else { trim_mark(s.split_whitespace().next().unwrap_or_default()).to_string() }
}

fn stopped(s: &str) -> bool {
    s.trim_end().ends_with(['.', '。', '．'])
}

/// A small letter at the start, except in names such as `iOS`.
fn small(s: &str) -> bool {
    let mut c = s.trim_start_matches(|c: char| !c.is_alphanumeric()).chars();
    c.next().is_some_and(char::is_lowercase) && !c.next().is_some_and(char::is_uppercase)
}

fn date(found: &mut Found, e: &Entry) {
    let (start, end) = (e.get("start"), e.get("end"));
    let readable = |s: &str| matches!(dates::read(s), Some(dates::Date::At(..)));
    let key = if start.is_empty() {
        "date_none"
    } else if !readable(start) || !(end.is_empty() || dates::read(end).is_some()) {
        "date_bad"
    } else if dates::late(start, end) {
        "date_late"
    } else {
        found.kept.push("date");
        return;
    };
    found.bad.push(json!({ "key": key }));
}

/// `lines` counts the lines a sentence takes on paper.
pub fn check(e: &Entry, lang: &str, level: i64, lines: impl Fn(&str) -> usize) -> Value {
    let mut found = Found::default();
    let did: Vec<String> = e.did.iter().map(|d| rich::plain(d)).collect();
    if !did.is_empty() {
        let cjk = is_cjk(lang);
        let w = words(lang);
        let lower: Vec<String> = did.iter().map(|d| low(d)).collect();
        let edge = match lang {
            "ko" => Edge::Front,
            "ja" | "zh-Hans" => Edge::None,
            _ => Edge::Both,
        };
        let where_ = |yes: &dyn Fn(usize) -> bool| -> Vec<usize> { (0..did.len()).filter(|i| yes(*i)).collect() };

        let most = if level >= 4 { 10 } else { 6 };
        match did.len() {
            0..3 => found.bad.push(json!({ "key": "few" })),
            n if n > most => found.bad.push(json!({ "key": "many" })),
            _ => found.kept.push("count"),
        }
        let bare = where_(&|i| !did[i].contains(|c: char| c.is_numeric()));
        found.add("numbers", if (did.len() - bare.len()) * 2 < did.len() { bare } else { vec![] }, vec![]);
        found.add("short", where_(&|i| if cjk { did[i].chars().count() < 12 } else { did[i].split_whitespace().count() < 6 }), vec![]);
        found.add("long", where_(&|i| lines(&e.did[i]) > 3), vec![]);
        if !cjk {
            found.add("capital", where_(&|i| small(&did[i])), vec![]);
        }
        let with = where_(&|i| stopped(&did[i]));
        let without = where_(&|i| !stopped(&did[i]));
        let odd = if with.is_empty() || without.is_empty() { vec![] } else if with.len() < without.len() { with } else { without };
        found.add("period", odd, vec![]);

        found.caught("weak", &lower, |d| {
            let d = trim_mark(d);
            let starts = |x: &&&str| d.starts_with(**x) && (edge == Edge::None || !d[x.len()..].starts_with(is_word));
            let ends = |x: &&&str| d.ends_with(**x) && (edge == Edge::None || !d[..d.len() - x.len()].ends_with(is_word));
            let longest = |yes: &dyn Fn(&&&str) -> bool| w.weak.iter().filter(yes).max_by_key(|x| x.len()).map(|x| x.to_string());
            longest(&starts).into_iter().chain(longest(&ends)).collect()
        });
        let all = |list: &'static [&'static str], edge: Edge| move |d: &str| list.iter().filter(|x| stands(d, x, edge).is_some()).map(|x| x.to_string()).collect::<Vec<_>>();
        let whole = if edge == Edge::Front { Edge::Both } else { edge };
        // `自我管理` is a word of its own, not the writer speaking.
        found.caught("pronoun", &lower, |d| all(w.pronoun, whole)(&d.replace("自我", "")));
        found.caught("cliche", &lower, all(w.cliche, edge));
        if !w.passive.is_empty() {
            found.caught("passive", &lower, |d| {
                let t: Vec<&str> = d.split_whitespace().map(trim_mark).collect();
                t.windows(2).filter(|p| w.passive.contains(&p[0]) && p[1].len() > 3 && w.participle.iter().any(|x| p[1].ends_with(x))).map(|p| p.join(" ")).collect()
            });
        }
        found.caught("filler", &lower, all(w.filler, edge));

        let mut starts: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, d) in lower.iter().enumerate() {
            let word = first_word(d, edge == Edge::None);
            if !word.is_empty() {
                starts.entry(word).or_default().push(i);
            }
        }
        let same: Vec<(String, Vec<usize>)> = starts.into_iter().filter(|s| s.1.len() >= 3).collect();
        found.add("same_start", same.iter().flat_map(|s| s.1.clone()).collect(), same.into_iter().map(|s| s.0).collect());
    }
    date(&mut found, e);
    json!({ "bad": found.bad, "good": found.kept.len(), "kept": found.kept })
}

pub fn one(doc: &Doc, e: &Entry) -> Value {
    check(e, &doc.about.lang, doc.about.level, |did| crate::paper::count_lines(doc, did))
}

/// Every checked entry of a resume, by its number.
pub fn whole(doc: &Doc) -> Value {
    let checked = doc.sections.iter().filter(|s| CHECKED.contains(&s.kind.as_str()));
    checked.flat_map(|s| &s.entries).map(|e| (e.id.to_string(), one(doc, e))).collect::<serde_json::Map<_, _>>().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(did: &[&str], start: &str, end: &str) -> Entry {
        let f = [("start", start), ("end", end)].map(|(k, v)| (k.to_string(), v.to_string())).into();
        Entry { did: did.iter().map(|d| d.to_string()).collect(), f, ..Entry::default() }
    }

    fn found(lang: &str, level: i64, did: &[&str]) -> Vec<String> {
        let v = check(&entry(did, "2020-01", "now"), lang, level, |d| d.chars().count() / 60 + 1);
        v["bad"].as_array().unwrap().iter().map(|b| b["key"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn a_good_entry_keeps_all_checks() {
        let ko = ["신규 회원 3만 명을 6주 만에 확보", "재구매 비율을 18%에서 31%로 개선", "광고비를 월 700만 원 절감하고 전환율 유지"];
        let v = check(&entry(&ko, "2020-01", "now"), "ko", 1, |_| 1);
        assert_eq!((v["bad"].as_array().unwrap().len(), &v["good"]), (0, &json!(11)));
        let en = ["Cut support reply time from 9 hours to 2", "Grew newsletter readers to 26,000 in one year", "Launched 12 product pages with a new layout"];
        assert_eq!(check(&entry(&en, "2020-01", "now"), "en", 1, |_| 1)["good"], 13);
    }

    #[test]
    fn tells_what_is_wrong_in_each_language() {
        let all = ["helped my very passionate team player friends", "It was approved by the board of directors.", "x"];
        assert_eq!(found("en", 1, &all), ["numbers", "short", "capital", "period", "weak", "pronoun", "cliche", "passive", "filler"]);
        for (lang, did, keys) in [
            ("ko", "저는 매우 열정적인 자세로 고객 응대 업무 담당", ["weak", "pronoun", "cliche", "filler"]),
            ("ja", "私は非常に積極的に新規顧客への営業を担当", ["weak", "pronoun", "cliche", "filler"]),
            ("zh-Hans", "我非常积极主动，处理客户投诉和退货等工作", ["weak", "pronoun", "cliche", "filler"]),
            ("es", "Responsable de mi equipo muy dinámico en la tienda", ["weak", "pronoun", "cliche", "filler"]),
            ("fr", "Responsable de mon équipe très dynamique en magasin", ["weak", "pronoun", "cliche", "filler"]),
            ("pt-BR", "Responsável por minha equipe muito dinâmica na loja", ["weak", "pronoun", "cliche", "filler"]),
        ] {
            let got = found(lang, 1, &[did]);
            assert!(keys.iter().all(|k| got.iter().any(|g| g == k)), "{lang}: {got:?}");
        }
        assert!(found("es", 1, &["El plan fue aprobado por la dirección en 2020"]).contains(&"passive".to_string()));
        assert!(!found("ko", 1, &["저장 공간을 나누어 내부 비용 30% 절감"]).contains(&"pronoun".to_string()));
        assert!(!found("zh-Hans", 1, &["制定自我管理流程，缩短周期30%以上"]).contains(&"pronoun".to_string()));
        assert!(!found("en", 1, &["iOS app rebuilt in 3 weeks with two people"]).contains(&"capital".to_string()));
    }

    #[test]
    fn counts_sentences_by_level_and_starts() {
        let seven = ["매출 1억 원 달성을 위한 계획 수립"; 7];
        assert_eq!(found("ko", 3, &seven), ["many", "same_start"]);
        assert_eq!(found("ko", 4, &seven), ["same_start"]);
        let blanks = ["매출 [__]% 개선을 위한 실험 설계", "재고 [__]건 점검 과정 자동화 완료", "고객 문의 답변 시간 단축 방법 정리"];
        assert_eq!(found("ko", 1, &blanks), ["numbers"]);
        assert_eq!(found("ko", 1, &[&"가나다 1".repeat(40), "신규 회원 3만 명을 6주 만에 확보", "재구매 비율을 18%에서 31%로 개선"]), ["long"]);
    }

    #[test]
    fn looks_only_at_dates_without_sentences() {
        for (start, end, want) in [("", "", "date_none"), ("봄", "", "date_bad"), ("2020-05", "2020-01", "date_late"), ("2020-01", "언젠가", "date_bad"), ("now", "", "date_bad")] {
            assert_eq!(check(&entry(&[], start, end), "ko", 1, |_| 1), json!({ "bad": [{ "key": want }], "good": 0, "kept": [] }));
        }
        assert_eq!(check(&entry(&[], "2020-01", ""), "ko", 1, |_| 1), json!({ "bad": [], "good": 1, "kept": ["date"] }));
    }
}
