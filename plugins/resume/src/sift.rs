//! Puts the lines of an old resume into sections by rules alone, for when no model answers. A line that fits nowhere is not lost:
//! it comes back in `left`.
use crate::ai::same_key;
use crate::clean::{DID_MAX, DIDS_MAX, ENTRIES_MAX, line, linkedin, unbullet};
use crate::dates;
use crate::doc::fields;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const HEADINGS: [(&str, &str); 14] = [
    ("contact", "contact|contact information|personal details|personal information|datos personales|contacto|coordonnées|informations personnelles|dados pessoais|contato|인적 사항|인적사항|연락처|기본 정보|個人情報|連絡先|基本情報|个人信息|联系方式|基本信息"),
    ("summary", "summary|professional summary|profile|about me|objective|resumen|resumen profesional|perfil|perfil profesional|sobre mí|profil|résumé|à propos|objectif|resumo|resumo profissional|sobre mim|objetivo|요약|소개|자기소개|한줄 소개|프로필|간단 소개|핵심 역량|要約|職務要約|自己紹介|自己PR|プロフィール|个人简介|自我评价|个人总结|简介|求职意向"),
    ("experience", "experience|work experience|professional experience|employment|employment history|work history|career|experiencia|experiencia laboral|experiencia profesional|expérience|expériences|expérience professionnelle|expériences professionnelles|parcours professionnel|experiência|experiência profissional|histórico profissional|경력|경력 사항|경력사항|업무 경험|직무 경험|업무 경력|경험|職歴|職務経歴|業務経験|经历|工作经历|工作经验|实习经历|职业经历"),
    ("projects", "projects|personal projects|selected projects|proyectos|projets|projets personnels|projetos|프로젝트|주요 프로젝트|プロジェクト|制作実績|项目|项目经历|项目经验"),
    ("education", "education|academic background|educación|formación|formación académica|formation|éducation|études|formations|educação|formação|formação acadêmica|escolaridade|학력|학력 사항|학력사항|교육|学歴|教育|教育背景|教育经历|学历"),
    ("certifications", "certifications|certificates|licenses|licenses and certifications|certificaciones|certificados|certifications et licences|certificats|certificações|자격증|자격 사항|자격사항|자격 및 면허|자격증 및 어학|資格|免許・資格|資格・免許|证书|资格证书|资格"),
    ("coursework", "coursework|relevant coursework|courses|cursos|cours|disciplinas|수업|수강 과목|교육 이수|주요 과목|履修科目|研修|课程|主修课程|培训经历"),
    ("involvement", "involvement|activities|extracurricular activities|volunteering|volunteer experience|leadership|voluntariado|actividades|bénévolat|activités|engagements|atividades|활동|대외 활동|대외활동|봉사 활동|봉사활동|동아리|活動|課外活動|ボランティア|校园经历|社团经历|志愿者经历|活动"),
    ("awards", "awards|honors|awards and honors|honors and awards|achievements|premios|reconocimientos|prix|distinctions|prêmios|reconhecimentos|수상|수상 경력|수상 내역|수상내역|受賞|受賞歴|表彰|获奖|获奖经历|荣誉|荣誉奖项"),
    ("publications", "publications|papers|publicaciones|publicações|출판|논문|저서|논문 및 저서|出版|論文|著作|业绩|发表论文|论文|出版物"),
    ("skills", "skills|technical skills|key skills|core skills|languages|skills and tools|habilidades|competencias|aptitudes|idiomas|compétences|langues|competências|기술|보유 기술|스킬|기술 스택|역량|외국어|어학|スキル|技術|語学|活かせる経験・知識|技能|专业技能|语言能力|技能特长"),
    ("references", "references|referees|referencias|références|referências|추천인|推薦者|推荐人|证明人"),
    ("military", "military|military service|servicio militar|service militaire|serviço militar|병역|병역 사항|병역사항|군 경력|兵役|服役经历"),
    ("agents", "ai agents|agentes de ia|agents ia|ai 에이전트|aiエージェント|ai 智能体|ai智能体"),
];
/// Words that title the whole page and are nobody's name.
const PAGE_TITLES: &str = "resume|cv|curriculum vitae|이력서|경력기술서|履歴書|職務経歴書|简历|个人简历|currículum|curriculum|currículo";

/// The section a line is the title of.
fn heading(s: &str) -> Option<&'static str> {
    let key = same_key(s);
    if key.is_empty() || s.chars().count() > 40 {
        return None;
    }
    HEADINGS.iter().find(|(_, words)| words.split('|').any(|w| same_key(w) == key)).map(|h| h.0)
}

fn is_page_title(s: &str) -> bool {
    let key = same_key(s);
    PAGE_TITLES.split('|').any(|w| same_key(w) == key)
}

pub fn is_title(s: &str) -> bool {
    heading(s).is_some() || is_page_title(s)
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_whitespace() || matches!(c, '|' | '•' | '(' | ')' | '<' | '>' | ',' | '，' | '、')).map(|w| w.trim_matches(|c: char| matches!(c, '.' | ';' | ':'))).filter(|w| !w.is_empty())
}

fn bare_label(w: &str) -> &str {
    // `Email:a@example.com` and `웹사이트:https://…` are written as one word.
    match w.find([':', '：']) {
        Some(i) if !w[i..].starts_with("://") => w[i..].trim_start_matches([':', '：']),
        _ => w,
    }
}

fn email(s: &str) -> Option<String> {
    words(s).map(bare_label).find(|w| w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.ends_with('.') && !b.contains('@'))).map(String::from)
}

fn site(s: &str) -> Option<String> {
    let ends = [".com", ".net", ".org", ".io", ".me", ".dev", ".kr", ".jp", ".cn", ".es", ".fr", ".br", ".co", ".page", ".site"];
    words(s).map(bare_label).find(|w| {
        let low = w.to_ascii_lowercase();
        let host = low.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or_default();
        !low.contains('@') && !low.contains("linkedin.com") && host.contains('.') && (low.starts_with("http") || low.starts_with("www.") || ends.iter().any(|e| host.ends_with(e)))
    }).map(String::from)
}

fn profile(s: &str) -> Option<String> {
    words(s).map(bare_label).find(|w| w.to_ascii_lowercase().contains("linkedin.com/in/") || w.starts_with("in/")).map(linkedin).filter(|id| !id.is_empty())
}

fn phone(s: &str) -> Option<String> {
    let ok = |c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | '.' | ' ' | '\u{a0}');
    s.split(|c| !ok(c)).map(|p| p.trim_matches(|c| matches!(c, ' ' | '.' | '-' | '\u{a0}'))).find(|p| {
        let n = p.chars().filter(char::is_ascii_digit).count();
        (9..=15).contains(&n) && period(p).is_none()
    }).map(line)
}

/// Words that only say what stands next to them.
const LABELS: &str = "email|e-mail|mail|phone|tel|mobile|cell|telephone|website|web|site|url|blog|portfolio|github|linkedin|address|name|이메일|메일|전화|전화번호|연락처|휴대폰|휴대전화|핸드폰|홈페이지|웹사이트|블로그|포트폴리오|링크드인|주소|이름|성명|メール|メールアドレス|電話|電話番号|携帯|携帯電話|住所|氏名|ウェブサイト|邮箱|电子邮箱|电话|手机|手机号|网站|地址|姓名|correo|correo electrónico|teléfono|móvil|sitio web|dirección|nombre|courriel|téléphone|portable|adresse|nom|telefone|celular|endereço|nome";

/// What a line says besides the things taken out of it, without the labels in front of those.
fn besides(row: &str, taken: &[String]) -> String {
    let bare = taken.iter().filter(|t| !t.is_empty()).fold(row.to_string(), |r, t| r.replacen(t.as_str(), "\t", 1));
    let bare = bare.split_whitespace().filter(|w| !w.to_ascii_lowercase().contains("linkedin.com/in/") && !w.starts_with("in/")).map(|w| format!("{w} ")).collect::<String>();
    let parts = bare.split(['|', '•', '·', '/', ',']).map(|p| {
        let p = p.trim().trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '(' | ')')).trim();
        if LABELS.split('|').any(|l| same_key(l) == same_key(p)) { "" } else { p }
    });
    parts.filter(|p| p.chars().any(char::is_alphanumeric)).collect::<Vec<_>>().join(", ")
}

/// What stands around a period in its line.
#[derive(Debug, Default, PartialEq)]
struct Around {
    /// Parted where the line has a gap or a bar.
    parts: Vec<String>,
    /// Written behind the period after a comma: `2020 - 2022, Lima`.
    place: String,
}

/// A period or a day somewhere in a line: its start, its end and the words around it.
fn period(s: &str) -> Option<(String, String, Around)> {
    let s = s.replace(['(', ')', '[', ']', '|', '\t', '（', '）'], " | ");
    let at: Vec<(usize, usize)> = s.split_whitespace().map(|w| (w.as_ptr() as usize - s.as_ptr() as usize, w.len())).collect();
    let trim = |t: &str| t.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '·' | '，')).to_string();
    let mut one: Option<(usize, usize, String, String)> = None;
    for (i, a) in at.iter().enumerate() {
        for b in at[i..].iter().take(11).rev() {
            let (from, to) = (a.0, b.0 + b.1);
            let text = trim(&s[from..to]);
            let (x, y) = dates::split(&text);
            let day = |t: &str| matches!(dates::read(t), Some(dates::Date::At(..)));
            let better = |o: &Option<(usize, usize, String, String)>| o.as_ref().is_none_or(|o| o.3.is_empty() && !y.is_empty() || o.3.is_empty() == y.is_empty() && to - from > o.1 - o.0);
            if day(&x) && (y.is_empty() || dates::read(&y).is_some()) && better(&one) {
                one = Some((from, to, x, y));
            }
        }
    }
    let (from, to, x, y) = one?;
    let clean = |t: &str| t.split('|').map(|p| trim(p).trim_matches(['-', '–', '—', ':', '/']).trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>();
    let behind = s[..to].ends_with([',', '，']) || s[to..].trim_start().starts_with([',', '，']);
    let (mut parts, mut after) = (clean(&s[..from]), clean(&s[to..]));
    let place = if behind && !after.is_empty() { after.remove(0) } else { String::new() };
    parts.append(&mut after);
    Some((x, y, Around { parts, place }))
}

/// `Shop, Lima` is a shop and its place. `Shop, Inc.` is a shop.
fn with_place(s: &str) -> Option<(&str, &str)> {
    let (name, place) = s.rsplit_once([',', '，']).map(|(a, b)| (a.trim(), b.trim()))?;
    let firm = ["inc", "ltd", "llc", "co", "corp", "gmbh", "sa", "sl", "ltda", "plc"].contains(&same_key(place).as_str());
    (!name.is_empty() && !place.is_empty() && !firm && place.chars().count() <= 30 && !place.contains(|c: char| c.is_ascii_digit())).then_some((name, place))
}

fn is_school(s: &str) -> bool {
    let low = s.to_lowercase();
    ["대학", "학교", "학원", "university", "college", "school", "institute", "academy", "universidad", "instituto", "escuela", "université", "école", "lycée", "institut", "universidade", "escola", "faculdade", "大学", "学校", "高校", "学院", "中学"].iter().any(|w| low.contains(w))
}

/// Takes `학점 3.9/4.5` and `Minor in Math` out of a line of a school. Gives what is left of the line.
fn studies(e: &mut Entry, row: &str) -> String {
    const GPA: &str = "학점|평점|평균 학점|성적|cumulative gpa|gpa|grade|nota media|promedio|moyenne|média|成績|绩点|平均绩点";
    const MINOR: &str = "부전공|복수전공|minor in|minor|副専攻|辅修|especialidad secundaria|mineure|formação complementar";
    let after = |p: &str, labels: &str| {
        let low = p.to_lowercase();
        let l = labels.split('|').find(|l| low.starts_with(*l))?;
        // Lower case can be longer than what was written, so the words are cut by their count of letters.
        let rest: String = p.chars().skip(l.chars().count()).collect();
        Some(rest.trim_start_matches([':', '：', ' ']).trim().to_string()).filter(|r| !r.is_empty())
    };
    let mut rest = vec![];
    for p in row.split(['•', '|', '·', '\t']).flat_map(|p| if p.contains(", ") { p.split(", ").collect() } else { vec![p] }).map(str::trim).filter(|p| !p.is_empty()) {
        let gpa = after(p, GPA).filter(|v| v.starts_with(|c: char| c.is_ascii_digit()));
        let used = match (gpa, after(p, MINOR)) {
            (Some(v), _) => e.put("gpa", &v),
            (_, Some(v)) => e.put("minor", &v),
            _ => false,
        };
        if !used {
            rest.push(p);
        }
    }
    rest.join(", ")
}

fn marked(s: &str) -> bool {
    unbullet(s) != s.trim()
}

/// The fields for the name of the thing and for the other half of its title.
fn heads(kind: &str) -> (&'static str, &'static str) {
    let first = if kind == "publications" { "title" } else { fields(kind).iter().find_map(|f| f.strip_suffix('*')).unwrap_or("name") };
    let other = match kind {
        "experience" => "role",
        "education" => "school",
        "projects" | "involvement" => "org",
        "certifications" | "awards" => "issuer",
        "coursework" => "school",
        "publications" => "venue",
        "military" => "branch",
        _ => "",
    };
    (first, other)
}

#[derive(Default)]
struct Entry {
    f: BTreeMap<String, String>,
    did: Vec<String>,
}

impl Entry {
    fn put(&mut self, field: &str, text: &str) -> bool {
        let free = !field.is_empty() && !text.is_empty() && text.chars().count() <= 200 && !self.f.contains_key(field);
        if free {
            self.f.insert(field.into(), text.into());
        }
        free
    }

    fn say(&mut self, text: &str) -> bool {
        let fits = self.did.len() < DIDS_MAX && text.chars().count() <= DID_MAX;
        if fits {
            self.did.push(text.into());
        }
        fits
    }
}

/// The lines of a section with dates. Each line with a period starts an entry.
fn dated(kind: &str, rows: &[&str], left: &mut Vec<String>) -> Vec<Entry> {
    let (first, other) = heads(kind);
    let mut out: Vec<Entry> = vec![];
    let mut waiting: Vec<&str> = vec![];
    let starts = |s: &str| !marked(s) && period(s).is_some_and(|p| p.2.parts.iter().map(|p| p.chars().count()).sum::<usize>() <= 100);
    let has_place = fields(kind).contains(&"place");
    let mut after_mark = false;
    for (i, row) in rows.iter().enumerate() {
        if starts(row) {
            let Some((x, y, around)) = period(row) else { continue };
            let mut e = Entry::default();
            if fields(kind).contains(&"start") {
                e.f.insert("start".into(), dates::value(&x));
                e.f.insert("end".into(), dates::value(&y));
            } else {
                e.f.insert("year".into(), dates::value(if y.is_empty() { &x } else { &y }));
            }
            e.f.retain(|_, v| !v.is_empty());
            let mut around = around;
            if kind == "education" {
                around.parts = around.parts.iter().map(|p| studies(&mut e, p)).filter(|p| !p.is_empty()).collect();
            }
            if let Some((name, place)) = Some(around.parts.as_slice()).filter(|p| has_place && p.len() == 1 && around.place.is_empty()).and_then(|p| with_place(&p[0])).map(|(a, b)| (a.to_string(), b.to_string())) {
                around = Around { parts: vec![name], place };
            }
            if !(has_place && e.put("place", &around.place)) && !around.place.is_empty() {
                around.parts.push(around.place.clone());
            }
            e.put(first, &around.parts.join(", "));
            for w in waiting.drain(..) {
                // At the right edge of a title stands its place.
                let w = match w.split_once('\t').filter(|_| has_place && !e.f.contains_key("place")) {
                    Some((name, place)) if e.put("place", &line(place)) => name.trim_end(),
                    _ => w,
                };
                if !e.put(first, w) && !e.put(other, w) {
                    left.push(w.into());
                }
            }
            out.push(e);
            after_mark = false;
            continue;
        }
        let title_next = rows.get(i + 1).is_some_and(|n| starts(n));
        let short = row.chars().count() <= 40;
        let Some(e) = out.last_mut() else {
            if marked(row) { left.push(line(row)) } else { waiting.push(row) }
            continue;
        };
        let cut = if kind == "education" && !marked(row) { studies(e, row) } else { String::new() };
        let row: &str = if kind == "education" && !marked(row) { &cut } else { row };
        if row.is_empty() {
            continue;
        }
        let said = if marked(row) {
            after_mark = true;
            e.say(&line(unbullet(row)))
        } else if title_next && short && (!e.did.is_empty() || e.f.contains_key(other)) {
            waiting.push(rows[i]);
            continue;
        } else if after_mark {
            // The rest of a sentence that went over the edge of the page.
            let last = e.did.last_mut().filter(|l| l.chars().count() + row.chars().count() < DID_MAX);
            last.map(|l| *l = format!("{l} {}", line(row))).is_some()
        } else if short && e.did.is_empty() && (e.put(first, &line(row)) || e.put(other, &line(row))) {
            true
        } else {
            e.say(&line(row))
        };
        if !said {
            left.push(line(row));
        }
    }
    left.extend(waiting.into_iter().map(line));
    // Which of the two lines holds the period differs, but a school is known by its name.
    for e in out.iter_mut().filter(|_| kind == "education") {
        let (degree, school) = (e.f.get(first).cloned().unwrap_or_default(), e.f.get(other).cloned().unwrap_or_default());
        if is_school(&degree) && !school.is_empty() && !is_school(&school) {
            e.f.extend([(first.to_string(), school), (other.to_string(), degree)]);
        }
    }
    let keep = |e: &Entry| e.f.contains_key(first);
    let (good, bad): (Vec<_>, Vec<_>) = out.into_iter().partition(keep);
    left.extend(bad.into_iter().flat_map(|e| e.f.into_values().chain(e.did)));
    good
}

pub fn sift(text: &str) -> Value {
    let rows: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut parts: Vec<(&str, Vec<&str>)> = vec![("contact", vec![])];
    for row in rows {
        match heading(row) {
            Some(kind) => parts.push((kind, vec![])),
            None => {
                if let Some(p) = parts.last_mut() {
                    p.1.push(row);
                }
            }
        }
    }
    let mut left: Vec<String> = vec![];
    let mut contact: BTreeMap<&str, String> = BTreeMap::new();
    let mut summary: Vec<String> = vec![];
    let mut sections: Vec<(&str, Vec<Entry>)> = vec![];
    for (n, (kind, rows)) in parts.iter().enumerate() {
        match *kind {
            "contact" => {
                for (i, row) in rows.iter().enumerate() {
                    let found = [("email", email(row)), ("linkedin", profile(row)), ("website", site(row)), ("phone", phone(row))];
                    let mut taken: Vec<String> = vec![];
                    for (key, v) in found {
                        if let Some(v) = v.filter(|_| !contact.contains_key(key)) {
                            taken.push(v.clone());
                            contact.insert(key, v);
                        }
                    }
                    let name = row.split(['|', '\t']).next().unwrap_or_default().trim();
                    let name = ["이름", "성명", "Name", "氏名", "姓名", "Nombre", "Nom", "Nome"].iter().find_map(|l| name.strip_prefix(l)?.trim_start().strip_prefix([':', '：'])).unwrap_or(name).trim();
                    let is_name = !name.is_empty() && name.chars().count() <= 40 && !is_page_title(name) && email(name).is_none() && phone(name).is_none() && site(name).is_none();
                    if n == 0 && is_name && !contact.contains_key("name") && (i == 0 || !contact.contains_key("email") && !contact.contains_key("phone")) {
                        contact.insert("name", line(name));
                        taken.push(name.into());
                    }
                    let rest = if taken.is_empty() { line(row) } else { besides(row, &taken) };
                    if !rest.is_empty() && !is_page_title(row) {
                        left.push(rest);
                    }
                }
            }
            "summary" => summary.extend(rows.iter().map(|r| line(unbullet(r)))),
            "skills" => {
                let (fit, long): (Vec<String>, Vec<String>) = rows.iter().map(|r| line(unbullet(r))).filter(|r| !r.is_empty()).partition(|r| r.chars().count() <= 500);
                left.extend(long);
                sections.push(("skills", fit.into_iter().map(|t| Entry { f: [("text".to_string(), t)].into(), did: vec![] }).collect()));
            }
            // Who they are to the person has to be told, so nothing here can be saved as it is.
            "references" => left.extend(rows.iter().map(|r| line(r))),
            kind => {
                let found = dated(kind, rows, &mut left);
                sections.push((kind, found));
            }
        }
    }
    let mut merged: Vec<(&str, Vec<Entry>)> = vec![];
    for (kind, entries) in sections {
        match merged.iter_mut().find(|m| m.0 == kind) {
            Some(m) => m.1.extend(entries),
            None => merged.push((kind, entries)),
        }
    }
    let sections: Vec<Value> = merged
        .into_iter()
        .filter(|s| !s.1.is_empty())
        .map(|(kind, mut entries)| {
            let more = entries.split_off(entries.len().min(ENTRIES_MAX));
            left.extend(more.into_iter().flat_map(|e| e.f.into_values().chain(e.did)));
            json!({ "kind": kind, "entries": entries.into_iter().map(|e| json!({ "f": e.f, "did": e.did, "check": [] })).collect::<Vec<_>>() })
        })
        .collect();
    json!({ "contact": contact, "summary": summary.join(" "), "sections": sections, "left": left })
}

/// The language a text is written in, by its letters and its small words.
pub fn language(text: &str) -> &'static str {
    let count = |from: char, to: char| text.chars().filter(|c| (from..=to).contains(c)).count();
    let (hangul, kana, han) = (count('가', '힣'), count('ぁ', 'ヿ'), count('一', '鿿'));
    let latin = text.chars().filter(|c| c.is_alphabetic() && *c < '\u{250}').count();
    if (hangul + kana + han) * 4 > latin {
        // Korean and Japanese resumes hold Chinese letters too.
        return if hangul >= kana && hangul * 4 >= han { "ko" } else if kana * 10 >= han { "ja" } else { "zh-Hans" };
    }
    // An address is in no language: `example.com` would count as Portuguese.
    let low = text.to_lowercase().split_whitespace().filter(|w| !w.contains('@') && !w.trim_end_matches('.').contains('.')).collect::<Vec<_>>().join(" ");
    let marks = [
        ("en", &["the", "and", "of", "for", "with", "in"][..]),
        ("es", &["el", "los", "las", "y", "con", "para", "del", "en"][..]),
        ("fr", &["le", "les", "et", "avec", "pour", "du", "des", "au"][..]),
        ("pt-BR", &["o", "os", "e", "com", "para", "do", "da", "em", "ção"][..]),
    ];
    let words: Vec<&str> = low.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    let score = |list: &[&str]| words.iter().filter(|w| list.contains(w)).count() * 10 / list.len();
    marks.iter().rev().max_by_key(|m| score(m.1)).filter(|m| score(m.1) > 0).map_or("en", |m| m.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_period_in_a_line() {
        for (s, want) in [
            ("들꽃상점 | 마케팅 팀장 | 2023.03 - 현재 (3년)", ("2023.03", "현재", "들꽃상점|마케팅 팀장|3년", "")),
            ("Shop, Lima\tJan 2015 – Present", ("Jan 2015", "Present", "Shop, Lima", "")),
            ("2015-2016 Beta", ("2015", "2016", "Beta", "")),
            ("2020년 3월 ~ 2021년 4월 모퉁이", ("2020년 3월", "2021년 4월", "모퉁이", "")),
            ("한빛대학교 경영학 2018", ("2018", "", "한빛대학교 경영학", "")),
            ("Shop\tJan 2015 - May 2016, Lima", ("Jan 2015", "May 2016", "Shop", "Lima")),
        ] {
            let (x, y, a) = period(s).unwrap();
            assert_eq!((x.as_str(), y.as_str(), a.parts.join("|").as_str(), a.place.as_str()), want, "{s}");
        }
        assert_eq!(period("매출 30% 증가"), None);
        assert_eq!(phone("2015.01 - 2016.06"), None);
        assert_eq!(phone("전화 010-0000-0000 / 서울").as_deref(), Some("010-0000-0000"));
    }

    #[test]
    fn keeps_what_stands_next_to_the_contacts() {
        let v = sift("김하늘\t마케터\n대한민국 서울  haneul@example.com  010-1234-5678  in/haneul-kim\n이메일: b@example.com | 주소: 서울 마포구\n");
        assert_eq!(v["contact"], json!({ "name": "김하늘", "email": "haneul@example.com", "phone": "010-1234-5678", "linkedin": "haneul-kim" }));
        assert_eq!(v["left"], json!(["마케터", "대한민국 서울", "이메일: b@example.com | 주소: 서울 마포구"]));
        let v = sift("Jane Park\nEmail: jane@example.com, Phone: +1 555 010 0000, San Jose, CA\n");
        assert_eq!(v["left"], json!(["San Jose, CA"]));
    }

    #[test]
    fn parts_a_place_and_the_marks_of_a_school() {
        let one = |text: &str| sift(text)["sections"][0]["entries"][0]["f"].clone();
        assert_eq!(one("경력\n마케터\nA사, 서울\t2017.06 - 2018.06\n- 매출 3억 달성"), json!({ "company": "A사", "place": "서울", "role": "마케터", "start": "2017-06", "end": "2018-06" }));
        assert_eq!(one("Experience\nShop, Inc. 2015 - 2016")["company"], "Shop, Inc.");
        assert_eq!(one("경력\n들꽃상점\t2020년 6월 - 현재, 서울"), json!({ "company": "들꽃상점", "place": "서울", "start": "2020-06", "end": "now" }));
        assert_eq!(one("학력\n경영학 학사\n한빛대학교\t2018, 대전\n부전공 통계학 • 학점 3.9/4.5"), json!({ "degree": "경영학 학사", "school": "한빛대학교", "place": "대전", "year": "2018", "minor": "통계학", "gpa": "3.9/4.5" }));
        assert_eq!(one("Experience\nShop\tLima\nAnalyst\t2015 - 2016"), json!({ "company": "Analyst", "role": "Shop", "place": "Lima", "start": "2015", "end": "2016" }));
        assert_eq!(one("Education\nBSc Design\nState University 2018\nGPA 3.7")["gpa"], "3.7");
    }

    #[test]
    fn guesses_the_language() {
        for (text, lang) in [
            ("경력 SQL Python 매출 분석", "ko"), ("職歴 営業を担当しました", "ja"), ("工作经历 负责销售", "zh-Hans"), ("Worked with the team and led sales for a shop in Lima", "en"),
            ("Jane Park\njane@example.com www.example.com\nExperience\nProduct Designer", "en"),
            ("Responsable de las ventas y del equipo con clientes en la tienda", "es"), ("Gestion des ventes et du magasin avec les équipes pour le client", "fr"), ("Gestão da equipe e do estoque com os clientes em loja", "pt-BR"),
        ] {
            assert_eq!(language(text), lang);
        }
    }

    #[test]
    fn knows_the_titles_of_seven_languages() {
        for (s, kind) in [("WORK EXPERIENCE", "experience"), ("경력 사항:", "experience"), ("■ 학력", "education"), ("スキル", "skills"), ("项目经历", "projects"), ("Formación académica", "education"), ("Compétences", "skills"), ("Resumo profissional", "summary")] {
            assert_eq!(heading(s), Some(kind), "{s}");
        }
        assert_eq!(heading("경력 7년의 마케터"), None);
    }
}
