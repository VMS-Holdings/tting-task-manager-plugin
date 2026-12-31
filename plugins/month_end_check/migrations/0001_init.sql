CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- Amounts are whole won. `rev` goes up with every change of a row. `batch` is what a file brought in, NULL when typed.
CREATE TABLE orgs (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  owner TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE months (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL REFERENCES orgs(id),
  month TEXT NOT NULL,
  closed INTEGER NOT NULL DEFAULT 0,
  book_balance INTEGER,
  closed_at INTEGER,
  reason TEXT NOT NULL DEFAULT '',
  -- What was fixed at the last closing, and at the one before: figures with the ids of their rows, and the open items.
  frozen TEXT NOT NULL DEFAULT '',
  before TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (org, month)
) STRICT;

CREATE TABLE batches (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  file TEXT NOT NULL,
  kind TEXT NOT NULL,
  rows INTEGER NOT NULL,
  at INTEGER NOT NULL,
  undone INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE members (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  no TEXT NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'person' CHECK (kind IN ('person', 'resident', 'group')),
  role TEXT NOT NULL DEFAULT '',
  joined TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'normal' CHECK (status IN ('normal', 'pending', 'check')),
  payer TEXT NOT NULL DEFAULT '',
  payer_relation TEXT NOT NULL DEFAULT '',
  opening INTEGER,
  UNIQUE (org, no)
) STRICT;

-- `date` is empty when only the month is known.
CREATE TABLE share_entries (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  member INTEGER NOT NULL REFERENCES members(id),
  month TEXT NOT NULL,
  date TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'pay' CHECK (kind IN ('pay', 'refund', 'carry')),
  amount INTEGER NOT NULL
) STRICT;
CREATE INDEX share_entries_at ON share_entries (org, month);
CREATE INDEX share_entries_member ON share_entries (member);

CREATE TABLE bank_txs (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  date TEXT NOT NULL,
  time TEXT NOT NULL DEFAULT '',
  payer TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  dir TEXT NOT NULL CHECK (dir IN ('in', 'out')),
  amount INTEGER NOT NULL,
  balance INTEGER,
  mark TEXT NOT NULL DEFAULT '' CHECK (mark IN ('', 'card', 'internal'))
) STRICT;
CREATE INDEX bank_txs_at ON bank_txs (org, date);

CREATE TABLE vouchers (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  date TEXT NOT NULL,
  summary TEXT NOT NULL DEFAULT '',
  debit TEXT NOT NULL DEFAULT '',
  credit TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL,
  approval_no TEXT NOT NULL DEFAULT '',
  dir TEXT NOT NULL DEFAULT 'none' CHECK (dir IN ('in', 'out', 'none'))
) STRICT;
CREATE INDEX vouchers_at ON vouchers (org, date);

CREATE TABLE approvals (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  no TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'spend' CHECK (kind IN ('spend', 'contract', 'general')),
  title TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  amount INTEGER,
  status TEXT NOT NULL DEFAULT 'waiting' CHECK (status IN ('waiting', 'review', 'approved')),
  decided TEXT NOT NULL DEFAULT '',
  paid TEXT NOT NULL DEFAULT '',
  UNIQUE (org, no)
) STRICT;

CREATE TABLE card_payments (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  code TEXT NOT NULL,
  date TEXT NOT NULL,
  store TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL,
  cancelled INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX card_payments_at ON card_payments (org, date);
CREATE INDEX card_payments_code ON card_payments (org, code);

CREATE TABLE projects (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  name TEXT NOT NULL,
  item TEXT NOT NULL DEFAULT '',
  plan INTEGER,
  needs_sign INTEGER NOT NULL DEFAULT 1,
  sign_rule TEXT NOT NULL DEFAULT '',
  UNIQUE (org, name)
) STRICT;

-- `month` counts only while no card payment has the same code: then the month of the payment does.
CREATE TABLE allocations (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  code TEXT NOT NULL,
  month TEXT NOT NULL,
  project INTEGER NOT NULL REFERENCES projects(id),
  amount INTEGER NOT NULL,
  approval_no TEXT NOT NULL DEFAULT '',
  allowed TEXT NOT NULL DEFAULT 'unknown' CHECK (allowed IN ('yes', 'no', 'unknown')),
  used_for TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX allocations_code ON allocations (org, code);

CREATE TABLE services (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  batch INTEGER,
  user_no TEXT NOT NULL,
  date TEXT NOT NULL,
  minutes INTEGER,
  project INTEGER NOT NULL REFERENCES projects(id),
  signed INTEGER NOT NULL DEFAULT 0,
  cancelled INTEGER NOT NULL DEFAULT 0,
  journal_at TEXT NOT NULL DEFAULT '',
  journal TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX services_at ON services (org, date);

-- `kind` share: `row` is in share_entries. book: in vouchers. A pair a person took apart stays with `undone`, so it is not made again.
CREATE TABLE links (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('share', 'book')),
  row INTEGER NOT NULL,
  tx INTEGER NOT NULL REFERENCES bank_txs(id),
  amount INTEGER NOT NULL,
  by TEXT NOT NULL CHECK (by IN ('auto', 'me', 'ai')),
  why TEXT NOT NULL DEFAULT '',
  undone INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX links_row ON links (kind, row);
CREATE INDEX links_tx ON links (tx);

CREATE TABLE corrections (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  tbl TEXT NOT NULL,
  row INTEGER NOT NULL,
  field TEXT NOT NULL,
  was TEXT NOT NULL,
  now TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX corrections_row ON corrections (tbl, row);

-- `value` is what was compared then. When it is another one now, the item comes back.
CREATE TABLE decisions (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  month TEXT NOT NULL,
  key TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('waiting', 'reason')),
  text TEXT NOT NULL DEFAULT '',
  person TEXT NOT NULL DEFAULT '',
  value TEXT NOT NULL,
  at INTEGER NOT NULL,
  UNIQUE (org, month, key)
) STRICT;

CREATE TABLE reported (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  month TEXT NOT NULL,
  doc TEXT NOT NULL,
  figure TEXT NOT NULL,
  value INTEGER NOT NULL
) STRICT;
CREATE INDEX reported_at ON reported (org, month);

-- Only ever added to. `vars` fill the text `log.<act>`.
CREATE TABLE log (
  id INTEGER PRIMARY KEY,
  org INTEGER NOT NULL,
  month TEXT NOT NULL DEFAULT '',
  key TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL CHECK (by IN ('me', 'ai', 'auto')),
  act TEXT NOT NULL,
  vars TEXT NOT NULL DEFAULT '{}',
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX log_at ON log (org, month, id);

-- The rows as they were before the last changes, for the undo right after one.
CREATE TABLE undos (
  id INTEGER PRIMARY KEY,
  body TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;

-- An answer of the model, kept until what it was asked about changes.
CREATE TABLE answers (
  key TEXT PRIMARY KEY,
  asked TEXT NOT NULL,
  body TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
