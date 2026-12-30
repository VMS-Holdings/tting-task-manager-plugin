//! Who is who between the staff here and the people of another plugin, by the ids of both.
use crate::db;
use crate::rpc::Out;
use rusqlite::Connection;

pub struct Link {
    pub theirs: String,
    pub name: String,
    pub staff: i64,
}

pub fn all(c: &Connection, plugin: &str) -> Out<Vec<Link>> {
    Ok(db::all(c, "SELECT theirs, name, staff FROM links WHERE plugin = ?1", [plugin], |r| Ok(Link { theirs: r.get(0)?, name: r.get(1)?, staff: r.get(2)? }))?)
}

/// The latest answer counts: an earlier one about either of the two goes.
pub fn put(c: &Connection, plugin: &str, theirs: &str, name: &str, staff: i64) -> Out<()> {
    c.execute("DELETE FROM links WHERE plugin = ?1 AND (theirs = ?2 OR staff = ?3)", (plugin, theirs, staff))?;
    c.execute("INSERT INTO links (plugin, theirs, name, staff) VALUES (?1, ?2, ?3, ?4)", (plugin, theirs, name, staff))?;
    Ok(())
}
