pub const ALL: [&str; 13] = ["video", "music", "storage", "work", "reading", "learning", "fitness", "shopping", "telecom", "home", "insurance", "loan", "other"];
/// Bills a person cannot simply stop. They are never put up for review.
pub const FIXED: [&str; 4] = ["telecom", "home", "insurance", "loan"];
/// Two of these usually do the same job.
pub const ALIKE: [&str; 4] = ["video", "music", "storage", "reading"];

pub fn known(id: &str) -> Option<&'static str> {
    ALL.into_iter().find(|c| *c == id)
}
