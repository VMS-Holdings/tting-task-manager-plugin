-- Money, quantities and rates are decimal text ("1200000", "199.99"); dates are "YYYY-MM-DD"; times are milliseconds.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE taxes (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, rate TEXT NOT NULL DEFAULT '0',
  parts TEXT NOT NULL DEFAULT '[]', -- ids of the taxes a group adds up; empty for one tax
  rev INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL
) STRICT;

CREATE TABLE contacts (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL DEFAULT '', company TEXT NOT NULL DEFAULT '',
  emails TEXT NOT NULL DEFAULT '[]', phone TEXT NOT NULL DEFAULT '',
  billing TEXT NOT NULL DEFAULT '', shipping TEXT NOT NULL DEFAULT '',
  terms TEXT NOT NULL DEFAULT '', currency TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
  hidden INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL
) STRICT;

CREATE TABLE items (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'service', unit TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '', rate TEXT NOT NULL DEFAULT '0', tax_id INTEGER,
  sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL
) STRICT;

CREATE TABLE docs (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('quote', 'invoice')), number TEXT NOT NULL, ref TEXT NOT NULL DEFAULT '',
  date TEXT NOT NULL, due TEXT NOT NULL DEFAULT '', terms TEXT NOT NULL DEFAULT '',
  contact_id INTEGER, currency TEXT NOT NULL, inclusive INTEGER NOT NULL DEFAULT 0,
  disc TEXT NOT NULL DEFAULT '0', disc_kind TEXT NOT NULL DEFAULT 'pct', disc_after_tax INTEGER NOT NULL DEFAULT 0,
  shipping TEXT NOT NULL DEFAULT '0', adjust_name TEXT NOT NULL DEFAULT '', adjust TEXT NOT NULL DEFAULT '0', round_to INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '', conditions TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft', -- quote: draft sent accepted declined invoiced; invoice: draft sent void
  before_status TEXT NOT NULL DEFAULT '', -- of a quote, before it became an invoice
  quote_id INTEGER, void_reason TEXT NOT NULL DEFAULT '',
  total TEXT NOT NULL DEFAULT '0',
  expect_date TEXT NOT NULL DEFAULT '', expect_note TEXT NOT NULL DEFAULT '', expect_quiet INTEGER NOT NULL DEFAULT 0,
  reminders INTEGER NOT NULL DEFAULT 0, reminded_on TEXT NOT NULL DEFAULT '',
  writeoff TEXT NOT NULL DEFAULT '0', writeoff_date TEXT NOT NULL DEFAULT '', writeoff_reason TEXT NOT NULL DEFAULT '',
  frozen TEXT NOT NULL DEFAULT '', -- what was printed when it was sent: me, to, look
  sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL,
  UNIQUE (kind, number)
) STRICT;
CREATE INDEX docs_contact ON docs (contact_id);

CREATE TABLE lines (
  id INTEGER PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES docs (id) ON DELETE CASCADE, pos INTEGER NOT NULL,
  kind TEXT NOT NULL DEFAULT 'item', item_id INTEGER, name TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  qty TEXT NOT NULL DEFAULT '1', unit TEXT NOT NULL DEFAULT '', rate TEXT NOT NULL DEFAULT '0',
  disc TEXT NOT NULL DEFAULT '0', disc_kind TEXT NOT NULL DEFAULT 'pct',
  tax_id INTEGER, tax TEXT NOT NULL DEFAULT '', -- the tax as it was when saved: {"name", "rate", "parts": [{"name", "rate"}]}
  amount TEXT NOT NULL DEFAULT '0'
) STRICT;
CREATE INDEX lines_doc ON lines (doc_id, pos);

CREATE TABLE payments (
  id INTEGER PRIMARY KEY, no INTEGER NOT NULL, doc_id INTEGER NOT NULL REFERENCES docs (id), date TEXT NOT NULL,
  method TEXT NOT NULL DEFAULT 'transfer', ref TEXT NOT NULL DEFAULT '', amount TEXT NOT NULL, fee TEXT NOT NULL DEFAULT '0',
  note TEXT NOT NULL DEFAULT '', sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL
) STRICT;
CREATE INDEX payments_doc ON payments (doc_id, date);

CREATE TABLE files (
  id INTEGER PRIMARY KEY, doc_id INTEGER REFERENCES docs (id) ON DELETE CASCADE, name TEXT NOT NULL, size INTEGER NOT NULL,
  path TEXT NOT NULL, created INTEGER NOT NULL
) STRICT;

-- `key` is empty for a note a person wrote; else a text key of `history.*` with its `vars`.
CREATE TABLE history (
  id INTEGER PRIMARY KEY, doc_id INTEGER REFERENCES docs (id) ON DELETE CASCADE, contact_id INTEGER REFERENCES contacts (id) ON DELETE CASCADE,
  at INTEGER NOT NULL, key TEXT NOT NULL DEFAULT '', vars TEXT NOT NULL DEFAULT '{}', text TEXT NOT NULL DEFAULT '', ai INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX history_doc ON history (doc_id, at);

CREATE TABLE drafts (kind TEXT PRIMARY KEY, doc TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
-- What a one-press undo puts back.
CREATE TABLE undo (token TEXT PRIMARY KEY, data TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
