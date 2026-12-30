//! The arithmetic of the ledger. A cell is one project, fiscal year, budget item and fund. Every number the screen, the tools and the
//! files show comes from `cells`. Amounts are whole hundredths of the currency.
use crate::db;
use crate::rpc::Out;
use rusqlite::{Connection, Row};
use std::collections::BTreeMap;

pub const OUT: &str = "out";
pub const IN: &str = "in";

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub start: u32,
    pub sample: bool,
    pub rev: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fund {
    pub id: i64,
    pub name: String,
    pub sample: bool,
    pub rev: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: i64,
    pub side: String,
    pub parent: Option<i64>,
    pub name: String,
    pub sample: bool,
    pub rev: i64,
}

/// The names everything hangs on, each in the order the person gave. `accounts` is the tree read from top to bottom.
#[derive(Debug, Clone, Default)]
pub struct Base {
    pub projects: Vec<Project>,
    pub funds: Vec<Fund>,
    pub accounts: Vec<Account>,
}

impl Base {
    pub fn load(c: &Connection) -> Out<Self> {
        let projects = db::all(c, "SELECT id, name, start_month, sample, rev FROM projects ORDER BY pos, id", [], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?, start: r.get(2)?, sample: r.get(3)?, rev: r.get(4)? })
        })?;
        let funds = db::all(c, "SELECT id, name, sample, rev FROM funds ORDER BY pos, id", [], |r| Ok(Fund { id: r.get(0)?, name: r.get(1)?, sample: r.get(2)?, rev: r.get(3)? }))?;
        let flat = db::all(c, "SELECT id, side, parent, name, sample, rev FROM accounts ORDER BY side DESC, pos, id", [], |r: &Row<'_>| {
            Ok(Account { id: r.get(0)?, side: r.get(1)?, parent: r.get(2)?, name: r.get(3)?, sample: r.get(4)?, rev: r.get(5)? })
        })?;
        fn walk(flat: &[Account], parent: Option<i64>, into: &mut Vec<Account>) {
            for a in flat.iter().filter(|a| a.parent == parent) {
                into.push(a.clone());
                walk(flat, Some(a.id), into);
            }
        }
        let mut accounts = vec![];
        walk(&flat, None, &mut accounts);
        Ok(Base { projects, funds, accounts })
    }

    pub fn project(&self, id: i64) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn fund(&self, id: i64) -> Option<&Fund> {
        self.funds.iter().find(|f| f.id == id)
    }

    pub fn account(&self, id: i64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// Only an item with nothing under it holds amounts.
    pub fn leaf(&self, id: i64) -> bool {
        self.account(id).is_some() && !self.accounts.iter().any(|a| a.parent == Some(id))
    }

    /// From the top item down to this one.
    pub fn line(&self, id: i64) -> Vec<&Account> {
        let mut up = vec![];
        let mut at = self.account(id);
        while let Some(a) = at {
            up.push(a);
            at = a.parent.and_then(|p| self.account(p));
        }
        up.reverse();
        up
    }

    /// 1 for a top item.
    pub fn depth(&self, id: i64) -> usize {
        self.line(id).len()
    }

    pub fn within(&self, id: i64, top: i64) -> bool {
        self.line(id).iter().any(|a| a.id == top)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub project: i64,
    pub account: i64,
    pub fund: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Sums {
    /// The first budget.
    pub base: i64,
    /// Approved changes.
    pub changes: i64,
    /// Changes still waiting. Never part of the budget.
    pub wait: i64,
    pub spent: i64,
    /// Ordered and not paid yet.
    pub open: i64,
}

impl Sums {
    pub fn budget(&self) -> i64 {
        self.base + self.changes
    }

    /// What can still be spent. Below zero when too much is spent or ordered.
    pub fn left(&self) -> i64 {
        self.budget() - self.spent - self.open
    }

    pub fn add(&mut self, o: &Sums) {
        self.base += o.base;
        self.changes += o.changes;
        self.wait += o.wait;
        self.spent += o.spent;
        self.open += o.open;
    }
}

/// Spent out of the budget in thousandths, rounded. None without a budget.
pub fn rate(budget: i64, spent: i64) -> Option<i64> {
    if budget <= 0 {
        return None;
    }
    let (n, d) = (i128::from(spent) * 1000, i128::from(budget));
    Some(((n.abs() * 2 + d) / (d * 2)) as i64 * n.signum() as i64)
}

/// Net payments of an order, refunds taken off.
pub const PAID: &str = "coalesce((SELECT sum(CASE WHEN s.refund THEN -s.amount ELSE s.amount END) FROM spends s WHERE s.order_id = o.id), 0)";

/// Every cell with an amount, of one project or of all of them. Both sides are here: `Base::account(..).side` tells them apart.
pub fn cells(c: &Connection, project: Option<i64>, year: i64) -> Out<BTreeMap<Key, Sums>> {
    let mut out: BTreeMap<Key, Sums> = BTreeMap::new();
    let mut each = |sql: &str, put: fn(&mut Sums, i64)| -> Out<()> {
        let rows = db::all(c, sql, (project, year), |r| Ok((Key { project: r.get(0)?, account: r.get(1)?, fund: r.get(2)? }, r.get::<_, i64>(3)?)))?;
        for (key, amount) in rows {
            put(out.entry(key).or_default(), amount);
        }
        Ok(())
    };
    each("SELECT project, account, fund, amount FROM budgets WHERE (?1 IS NULL OR project = ?1) AND year = ?2 AND amount <> 0", |s, v| s.base += v)?;
    let lines = |status: &str| {
        format!("SELECT h.project, l.account, l.fund, sum(l.amount) FROM change_lines l JOIN changes h ON h.id = l.change WHERE (?1 IS NULL OR h.project = ?1) AND h.year = ?2 AND h.status = '{status}' GROUP BY 1, 2, 3")
    };
    each(&lines("ok"), |s, v| s.changes += v)?;
    each(&lines("wait"), |s, v| s.wait += v)?;
    each("SELECT project, account, fund, sum(CASE WHEN refund THEN -amount ELSE amount END) FROM spends WHERE (?1 IS NULL OR project = ?1) AND year = ?2 GROUP BY 1, 2, 3", |s, v| s.spent += v)?;
    each(&format!("SELECT o.project, o.account, o.fund, max(0, o.amount - {PAID}) FROM orders o WHERE (?1 IS NULL OR o.project = ?1) AND o.year = ?2 AND o.status = 'open'"), |s, v| s.open += v)?;
    Ok(out)
}

/// The fiscal year a day falls in: the year it begins in. `day` is `YYYY-MM-DD`.
pub fn fiscal_year(day: &str, start: u32) -> i64 {
    let year: i64 = day.get(0..4).and_then(|y| y.parse().ok()).unwrap_or(0);
    let month: u32 = day.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    if month >= start { year } else { year - 1 }
}
