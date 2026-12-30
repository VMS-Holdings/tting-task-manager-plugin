-- Money is an integer of the smallest unit of its currency. `base` columns are in the currency of the books.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE people (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, name TEXT NOT NULL, team TEXT NOT NULL DEFAULT '',
  inside INTEGER NOT NULL DEFAULT 1, me INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX people_me ON people (me) WHERE me;

-- What is remembered of a card: only its last four digits.
CREATE TABLE wallet (
  last4 TEXT PRIMARY KEY, name TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT 'personal_corp',
  person INTEGER REFERENCES people (id), sample INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE categories (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, parent INTEGER REFERENCES categories (id) ON DELETE CASCADE,
  name TEXT NOT NULL, code TEXT NOT NULL DEFAULT '', is_on INTEGER NOT NULL DEFAULT 1, sort INTEGER NOT NULL DEFAULT 0,
  limit_kind TEXT NOT NULL DEFAULT 'none', limit_amount INTEGER, time_from TEXT NOT NULL DEFAULT '', time_to TEXT NOT NULL DEFAULT '',
  no_deduct INTEGER NOT NULL DEFAULT 0, need_others INTEGER NOT NULL DEFAULT 0, need_memo INTEGER NOT NULL DEFAULT 0,
  memo_hint TEXT NOT NULL DEFAULT '', receipt TEXT NOT NULL DEFAULT 'common',
  sample_before TEXT, sample_rev INTEGER, sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE auto_rules (
  id INTEGER PRIMARY KEY, shop TEXT NOT NULL, shop_key TEXT NOT NULL UNIQUE,
  category INTEGER REFERENCES categories (id) ON DELETE SET NULL, memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL
);

CREATE TABLE reports (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, title TEXT NOT NULL, title_auto INTEGER NOT NULL DEFAULT 1,
  state TEXT NOT NULL DEFAULT 'draft', submitter TEXT NOT NULL DEFAULT '', approver TEXT NOT NULL DEFAULT '',
  submitted_on TEXT, resubmitted_on TEXT, submitted_at INTEGER, returned_on TEXT, return_reason TEXT NOT NULL DEFAULT '', approved_on TEXT,
  fields TEXT NOT NULL DEFAULT '[]', exported_on TEXT,
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE card_lines (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, time TEXT NOT NULL DEFAULT '',
  issuer TEXT NOT NULL DEFAULT '', last4 TEXT NOT NULL DEFAULT '', approval_no TEXT NOT NULL DEFAULT '',
  shop TEXT NOT NULL, biz_no TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '',
  supply INTEGER, vat INTEGER NOT NULL DEFAULT 0, service INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL, currency TEXT NOT NULL,
  deductible INTEGER, remark TEXT NOT NULL DEFAULT '', nth INTEGER NOT NULL DEFAULT 1,
  cancels INTEGER REFERENCES card_lines (id) ON DELETE CASCADE, receipt TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE expenses (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  amount INTEGER NOT NULL, currency TEXT NOT NULL, rate TEXT, base INTEGER NOT NULL, vat INTEGER NOT NULL DEFAULT 0, vat_manual INTEGER NOT NULL DEFAULT 0,
  shop TEXT NOT NULL, biz_no TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '',
  date TEXT NOT NULL, time TEXT NOT NULL DEFAULT '', method TEXT NOT NULL, last4 TEXT NOT NULL DEFAULT '', approval_no TEXT NOT NULL DEFAULT '',
  person INTEGER NOT NULL REFERENCES people (id),
  category INTEGER REFERENCES categories (id) ON DELETE SET NULL, category_by TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '', memo_by TEXT NOT NULL DEFAULT '', share_mode TEXT NOT NULL DEFAULT 'equal',
  refund INTEGER NOT NULL DEFAULT 0, refund_manual INTEGER, source TEXT NOT NULL DEFAULT 'manual', notes TEXT NOT NULL DEFAULT '[]', doubts TEXT NOT NULL DEFAULT '[]',
  card_line INTEGER REFERENCES card_lines (id) ON DELETE SET NULL, split_of TEXT NOT NULL DEFAULT '',
  report INTEGER REFERENCES reports (id) ON DELETE SET NULL, report_sort INTEGER NOT NULL DEFAULT 0,
  -- Written when the report is submitted (category and its limit) and when it is approved (what counted, broke a rule and was booked).
  held TEXT, frozen TEXT,
  returned_on TEXT, return_reason TEXT NOT NULL DEFAULT '', exported_on TEXT, fine_print TEXT NOT NULL DEFAULT '',
  trashed_at INTEGER, sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE INDEX expenses_report ON expenses (report);
CREATE INDEX expenses_line ON expenses (card_line);

CREATE TABLE attendees (
  expense INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE, person INTEGER NOT NULL REFERENCES people (id),
  sort INTEGER NOT NULL, share INTEGER NOT NULL, PRIMARY KEY (expense, person)
);

-- The bytes are in `<data>/files/<id>`. `thumb` is a small JPEG in base64, made by the screen.
CREATE TABLE files (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, type TEXT NOT NULL, size INTEGER NOT NULL, thumb TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL
);
CREATE TABLE receipts (
  expense INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE, file TEXT NOT NULL REFERENCES files (id), sort INTEGER NOT NULL,
  PRIMARY KEY (expense, file)
);
CREATE TABLE report_files (report INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE, file TEXT NOT NULL REFERENCES files (id), sort INTEGER NOT NULL, PRIMARY KEY (report, file));

-- Receipts being read. state: reading, matched, made, ask, failed.
CREATE TABLE receipt_jobs (
  id INTEGER PRIMARY KEY, file TEXT NOT NULL REFERENCES files (id), state TEXT NOT NULL, error TEXT NOT NULL DEFAULT '',
  found TEXT, candidates TEXT NOT NULL DEFAULT '[]', expense INTEGER REFERENCES expenses (id) ON DELETE SET NULL,
  sample INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL
);

CREATE TABLE history (
  id INTEGER PRIMARY KEY, report INTEGER REFERENCES reports (id) ON DELETE CASCADE, expense INTEGER REFERENCES expenses (id) ON DELETE CASCADE,
  at INTEGER NOT NULL, who TEXT NOT NULL, what TEXT NOT NULL, field TEXT NOT NULL DEFAULT '', before TEXT NOT NULL DEFAULT '', after TEXT NOT NULL DEFAULT '', shop TEXT NOT NULL DEFAULT ''
);
CREATE TABLE comments (id INTEGER PRIMARY KEY, report INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE, who TEXT NOT NULL, at INTEGER NOT NULL, text TEXT NOT NULL);

-- Two expenses a person said are not the same one. `print` is what they were then: it no longer counts once either changes.
CREATE TABLE not_same (a INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE, b INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE, print TEXT NOT NULL, PRIMARY KEY (a, b));

CREATE TABLE report_fields (
  id INTEGER PRIMARY KEY, label TEXT NOT NULL, kind TEXT NOT NULL, required INTEGER NOT NULL DEFAULT 0, hint TEXT NOT NULL DEFAULT '',
  options TEXT NOT NULL DEFAULT '[]', initial TEXT NOT NULL DEFAULT '', sort INTEGER NOT NULL
);
CREATE TABLE forms (id INTEGER PRIMARY KEY, unit TEXT NOT NULL, name TEXT NOT NULL, columns TEXT NOT NULL, first INTEGER NOT NULL DEFAULT 0, sort INTEGER NOT NULL);

-- What the review said, with the print of what it looked at.
CREATE TABLE reviews (
  expense INTEGER PRIMARY KEY REFERENCES expenses (id) ON DELETE CASCADE, by TEXT NOT NULL, at INTEGER NOT NULL, print TEXT NOT NULL,
  answer TEXT NOT NULL, fine INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE rates (currency TEXT NOT NULL, base TEXT NOT NULL, date TEXT NOT NULL, rate TEXT NOT NULL, PRIMARY KEY (currency, base, date));
CREATE TABLE holidays (country TEXT NOT NULL, year INTEGER NOT NULL, days TEXT NOT NULL, PRIMARY KEY (country, year));
