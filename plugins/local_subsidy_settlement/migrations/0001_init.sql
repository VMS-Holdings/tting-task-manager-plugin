-- Money is whole won. Funds are always in this order: 1 province, 2 city or county, 3 own share.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE projects (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  region TEXT NOT NULL DEFAULT '',
  year INTEGER,
  start_date TEXT,
  end_date TEXT,
  org TEXT NOT NULL DEFAULT '',
  escrow INTEGER NOT NULL DEFAULT 0,
  national TEXT NOT NULL DEFAULT 'unknown' CHECK (national IN ('none', 'yes', 'unknown')),
  contract TEXT NOT NULL DEFAULT 'subsidy' CHECK (contract IN ('subsidy', 'consign')),
  g1 INTEGER NOT NULL DEFAULT 0, g2 INTEGER NOT NULL DEFAULT 0, g3 INTEGER NOT NULL DEFAULT 0,
  method TEXT NOT NULL DEFAULT '' CHECK (method IN ('', 'simple', 'ratio')),
  floor10 INTEGER NOT NULL DEFAULT 0,
  memo TEXT NOT NULL DEFAULT '',
  tab TEXT NOT NULL DEFAULT 'bank',
  opened_at INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE categories (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL,
  name TEXT NOT NULL,
  pos INTEGER NOT NULL,
  b1 INTEGER NOT NULL DEFAULT 0, b2 INTEGER NOT NULL DEFAULT 0, b3 INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX categories_project ON categories (project, pos);

CREATE TABLE accounts (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('escrow', 'own')),
  name TEXT NOT NULL DEFAULT '',
  -- What the person typed. NULL: the balance of the last line counts.
  balance INTEGER,
  balance_date TEXT,
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (project, kind)
) STRICT;

CREATE TABLE lines (
  id INTEGER PRIMARY KEY,
  account INTEGER NOT NULL,
  date TEXT NOT NULL,
  time TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  party TEXT NOT NULL DEFAULT '',
  money_in INTEGER NOT NULL DEFAULT 0,
  money_out INTEGER NOT NULL DEFAULT 0,
  balance INTEGER,
  seq INTEGER NOT NULL DEFAULT 0,
  kind TEXT NOT NULL DEFAULT 'none',
  note TEXT NOT NULL DEFAULT '',
  -- A suggestion is JSON: {kind, by: 'rule' | 'ai', why, category, text}. It counts for nothing until the person takes it.
  guess TEXT,
  batch TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1,
  CHECK ((money_in > 0) <> (money_out > 0))
) STRICT;
CREATE INDEX lines_order ON lines (account, date, time, seq, id);
CREATE INDEX lines_batch ON lines (batch) WHERE batch <> '';

CREATE TABLE spendings (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL,
  -- NULL: in the books, not yet paid from the bank.
  line INTEGER,
  date TEXT NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  party TEXT NOT NULL DEFAULT '',
  pay TEXT NOT NULL DEFAULT 'transfer' CHECK (pay IN ('card', 'transfer', 'other')),
  number TEXT NOT NULL DEFAULT '',
  category INTEGER NOT NULL,
  a1 INTEGER NOT NULL DEFAULT 0, a2 INTEGER NOT NULL DEFAULT 0, a3 INTEGER NOT NULL DEFAULT 0,
  d1 INTEGER NOT NULL DEFAULT 0, d2 INTEGER NOT NULL DEFAULT 0, d3 INTEGER NOT NULL DEFAULT 0,
  opinion TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX spendings_project ON spendings (project, date, id);
CREATE INDEX spendings_line ON spendings (line);
CREATE INDEX spendings_category ON spendings (category);

CREATE TABLE cancels (
  id INTEGER PRIMARY KEY,
  spending INTEGER NOT NULL,
  -- NULL: the money has not come back yet.
  line INTEGER,
  date TEXT NOT NULL,
  a1 INTEGER NOT NULL DEFAULT 0, a2 INTEGER NOT NULL DEFAULT 0, a3 INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX cancels_spending ON cancels (spending);
CREATE INDEX cancels_line ON cancels (line);

CREATE TABLE returns (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('interest_escrow', 'interest_own', 'income', 'vat')),
  -- NULL: the sum of the bank lines of this kind.
  amount INTEGER,
  reason TEXT NOT NULL DEFAULT '',
  reinvested INTEGER NOT NULL DEFAULT 0,
  a1 INTEGER NOT NULL DEFAULT 0, a2 INTEGER NOT NULL DEFAULT 0, a3 INTEGER NOT NULL DEFAULT 0,
  -- The person changed the split by hand, so it is not made again when the amount changes.
  by_hand INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (project, kind)
) STRICT;

CREATE TABLE reasons (
  category INTEGER NOT NULL,
  fund INTEGER NOT NULL CHECK (fund BETWEEN 1 AND 3),
  text TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (category, fund)
) STRICT;

CREATE TABLE forms (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  sheets TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- Which column of a bank file is what, by the words of its header row.
CREATE TABLE bank_columns (
  header TEXT PRIMARY KEY,
  roles TEXT NOT NULL
) STRICT;

-- What the last changes took away, for ten minutes.
CREATE TABLE undo (
  token TEXT PRIMARY KEY,
  project INTEGER,
  at INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;
