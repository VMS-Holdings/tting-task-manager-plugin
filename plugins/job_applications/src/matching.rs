//! Which experiences and old answers are near a question, and names of other companies in an answer. Without the model.
use std::collections::HashSet;

fn pieces(text: &str) -> HashSet<(char, char)> {
    let c: Vec<char> = text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    c.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Kinds of two-letter pieces of `queries` (each cut by itself) found in the title or a tag (3 points) or in the body (1 point).
pub fn score(queries: &[&str], title: &str, tags: &[String], body: &str) -> i64 {
    let asked: HashSet<_> = queries.iter().flat_map(|q| pieces(q)).collect();
    let head: HashSet<_> = pieces(title).into_iter().chain(tags.iter().flat_map(|t| pieces(t))).collect();
    let body = pieces(body);
    asked.iter().map(|p| if head.contains(p) { 3 } else { i64::from(body.contains(p)) }).sum()
}

fn low(text: &str) -> Vec<char> {
    text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// `name` as `text` writes it. A name in Latin letters is not found inside a longer word.
pub fn find(text: &str, name: &str) -> Option<String> {
    let (c, n) = (low(text), low(name.trim()));
    if n.len() < 2 {
        return None;
    }
    let latin = |c: Option<&char>| c.is_some_and(|c| c.is_alphabetic() && (*c as u32) < 0x250);
    let cut = |a: Option<&char>, b: Option<&char>| latin(a) && latin(b);
    let at = c.windows(n.len()).enumerate().position(|(i, w)| {
        w == n && !(i > 0 && cut(c.get(i - 1), n.first())) && !cut(n.last(), c.get(i + n.len()))
    })?;
    Some(text.chars().skip(at).take(n.len()).collect())
}

/// Names out of `companies` that `text` holds and that are not part of `own`. Two letters or more, any case, each once.
pub fn others(text: &str, own: &str, companies: &[String]) -> Vec<String> {
    let own = own.to_lowercase();
    let mut seen = HashSet::new();
    let names = companies.iter().map(|c| c.trim()).filter(|c| !own.contains(&c.to_lowercase()));
    names.filter(|c| find(text, c).is_some() && seen.insert(c.to_lowercase())).map(String::from).collect()
}
