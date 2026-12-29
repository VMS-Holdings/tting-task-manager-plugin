use crate::rpc::Out;
use crate::text::Texts;
use crate::{money, prefs};
use chrono::NaiveDate;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Arc;

/// What every piece of work needs to know: which ledger, whose language, which day.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub lang: String,
    pub today: NaiveDate,
    pub texts: Arc<Texts>,
    pub data: PathBuf,
    pub cur: String,
}

impl<'a> Cx<'a> {
    pub fn new(c: &'a Connection, lang: &str, today: NaiveDate, texts: Arc<Texts>, data: PathBuf) -> Out<Self> {
        Ok(Cx { c, lang: lang.into(), today, texts, data, cur: prefs::currency(c, lang)? })
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn places(&self) -> u32 {
        money::places(&self.cur)
    }

    /// `71,500원`
    pub fn show(&self, minor: i64) -> String {
        money::show(minor, &self.cur, &self.lang)
    }

    /// `71,500`
    pub fn bare(&self, minor: i64) -> String {
        money::bare(minor, &self.cur, &self.lang)
    }

    /// `9,090.909091`: the price of one unit
    pub fn price(&self, fine: i64) -> String {
        money::price(fine, &self.cur, &self.lang)
    }
}
