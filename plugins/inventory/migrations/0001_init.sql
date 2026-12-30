-- Quantities are whole numbers, 10,000 times the real one. Prices are 1,000 times. Times are milliseconds since 1970, UTC.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  sku TEXT NOT NULL,
  barcode TEXT NOT NULL DEFAULT '',
  -- '', 'art:<name>' or 'f:<file id>'
  photo TEXT NOT NULL DEFAULT '',
  buy INTEGER NOT NULL DEFAULT 0,
  sell INTEGER NOT NULL DEFAULT 0,
  -- NULL is "not set", which is not the same as 0
  safety INTEGER,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX items_sku ON items (lower(sku)) WHERE deleted_at IS NULL;
CREATE INDEX items_barcode ON items (barcode);

CREATE TABLE attrs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('text', 'number', 'date', 'barcode', 'file')),
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- A file attribute keeps the id of the file.
CREATE TABLE item_values (
  item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  attr_id INTEGER NOT NULL REFERENCES attrs (id) ON DELETE CASCADE,
  value TEXT NOT NULL,
  PRIMARY KEY (item_id, attr_id)
) STRICT;

-- What changed in an item. Stock is not here: the records are.
CREATE TABLE item_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  action TEXT NOT NULL CHECK (action IN ('add', 'edit', 'delete', 'restore')),
  field TEXT NOT NULL DEFAULT '',
  -- the name of the attribute at that time
  attr TEXT NOT NULL DEFAULT '',
  before TEXT NOT NULL DEFAULT '',
  after TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX item_log_item ON item_log (item_id, id);

CREATE TABLE partners (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('supplier', 'customer')),
  name TEXT NOT NULL,
  phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  mime TEXT NOT NULL,
  size INTEGER NOT NULL,
  data BLOB NOT NULL,
  at INTEGER NOT NULL
) STRICT;

CREATE TABLE txs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('in', 'out', 'adjust')),
  at INTEGER NOT NULL,
  partner_id INTEGER REFERENCES partners (id),
  memo TEXT NOT NULL DEFAULT '',
  -- the stock an item started with
  initial INTEGER NOT NULL DEFAULT 0,
  version INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  reason TEXT NOT NULL DEFAULT '',
  -- one press of the button is one record
  token TEXT UNIQUE,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX txs_at ON txs (at, id);

-- `delta` is what the record does to the stock: an adjustment keeps the difference, not the new quantity.
CREATE TABLE tx_lines (
  tx_id INTEGER NOT NULL REFERENCES txs (id) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES items (id),
  pos INTEGER NOT NULL,
  delta INTEGER NOT NULL,
  PRIMARY KEY (tx_id, item_id)
) STRICT;
CREATE INDEX tx_lines_item ON tx_lines (item_id);

CREATE TABLE tx_files (
  tx_id INTEGER NOT NULL REFERENCES txs (id) ON DELETE CASCADE,
  file_id INTEGER NOT NULL REFERENCES files (id),
  pos INTEGER NOT NULL,
  PRIMARY KEY (tx_id, file_id)
) STRICT;

-- Every version of a record, the newest too. `body` is JSON: kind, at, partner, memo, files, lines [{ item, qty, delta }].
CREATE TABLE tx_versions (
  tx_id INTEGER NOT NULL REFERENCES txs (id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  at INTEGER NOT NULL,
  body TEXT NOT NULL,
  PRIMARY KEY (tx_id, version)
) STRICT;

-- `lines` is JSON: [{ item, qty, seen }], qty may be null.
CREATE TABLE drafts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('in', 'out', 'adjust')),
  at INTEGER,
  partner_id INTEGER REFERENCES partners (id),
  memo TEXT NOT NULL DEFAULT '',
  lines TEXT NOT NULL DEFAULT '[]',
  files TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
