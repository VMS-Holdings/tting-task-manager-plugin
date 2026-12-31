-- Amounts are whole numbers in the smallest unit of their currency. Quantities, prices and rates are decimal text, never floats.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE suppliers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  name_key TEXT NOT NULL,
  aliases TEXT NOT NULL DEFAULT '[]',
  currency TEXT,
  terms TEXT,
  date_order TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  -- `revs` here and below: the `rev` in which each field changed last. It tells a save that crossed another one.
  revs TEXT NOT NULL DEFAULT '{}',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE accounts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  supplier_id INTEGER NOT NULL REFERENCES suppliers (id) ON DELETE CASCADE,
  account TEXT NOT NULL,
  account_key TEXT NOT NULL,
  how TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL,
  UNIQUE (supplier_id, account_key)
) STRICT;

-- What a person set by hand before: `pair` is a line of an invoice and the order line it stands for, `kind` a line and its kind of cost.
CREATE TABLE memories (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  supplier_id INTEGER NOT NULL REFERENCES suppliers (id) ON DELETE CASCADE,
  what TEXT NOT NULL,
  from_key TEXT NOT NULL,
  from_text TEXT NOT NULL,
  to_key TEXT NOT NULL,
  to_text TEXT NOT NULL,
  at INTEGER NOT NULL,
  UNIQUE (supplier_id, what, from_key)
) STRICT;

CREATE TABLE kinds (key TEXT PRIMARY KEY, name TEXT NOT NULL) STRICT;

CREATE TABLE orders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  number TEXT NOT NULL,
  number_key TEXT NOT NULL,
  supplier_id INTEGER REFERENCES suppliers (id),
  ship TEXT NOT NULL DEFAULT '',
  currency TEXT NOT NULL DEFAULT '',
  subtotal INTEGER,
  tax INTEGER,
  total INTEGER,
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  revs TEXT NOT NULL DEFAULT '{}',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX orders_number ON orders (number_key);

CREATE TABLE order_lines (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  order_id INTEGER NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  part_no TEXT NOT NULL DEFAULT '',
  qty TEXT,
  unit TEXT NOT NULL DEFAULT '',
  price TEXT,
  amount INTEGER,
  received TEXT
) STRICT;
CREATE INDEX order_lines_order ON order_lines (order_id, n);

-- In the base currency.
CREATE TABLE costs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ship TEXT NOT NULL,
  ship_key TEXT NOT NULL,
  voyage TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL,
  first INTEGER NOT NULL DEFAULT 0,
  revised INTEGER,
  before INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  revs TEXT NOT NULL DEFAULT '{}',
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (ship_key, voyage, kind, sample)
) STRICT;

CREATE TABLE invoices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  number TEXT NOT NULL DEFAULT '',
  number_key TEXT NOT NULL DEFAULT '',
  supplier_id INTEGER REFERENCES suppliers (id),
  order_no TEXT NOT NULL DEFAULT '',
  order_id INTEGER REFERENCES orders (id) ON DELETE SET NULL,
  -- 1: a person chose the order, or that there is none.
  order_hand INTEGER NOT NULL DEFAULT 0,
  mode TEXT NOT NULL DEFAULT 'order',
  bill_to TEXT NOT NULL DEFAULT '',
  issued TEXT,
  received TEXT NOT NULL,
  due TEXT,
  terms TEXT NOT NULL DEFAULT '',
  currency TEXT NOT NULL DEFAULT '',
  rate TEXT,
  rate_date TEXT,
  subtotal INTEGER,
  tax INTEGER,
  total INTEGER,
  ship TEXT NOT NULL DEFAULT '',
  voyage TEXT NOT NULL DEFAULT '',
  account TEXT NOT NULL DEFAULT '',
  deliver_to TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'new',
  opinion TEXT NOT NULL DEFAULT '',
  decided_at INTEGER,
  decided_result TEXT,
  -- The account a person said they checked, and how. Another account takes the check away.
  account_ok TEXT NOT NULL DEFAULT '',
  account_how TEXT NOT NULL DEFAULT '',
  account_at INTEGER,
  -- '' | waiting | reading | failed | stopped
  reading TEXT NOT NULL DEFAULT '',
  read_error TEXT NOT NULL DEFAULT '',
  read_by TEXT NOT NULL DEFAULT '',
  read_lines TEXT NOT NULL DEFAULT 'replace',
  -- Counts the readings: an answer to an older one is thrown away.
  read_n INTEGER NOT NULL DEFAULT 0,
  read_ai INTEGER NOT NULL DEFAULT 0,
  -- Where each field came from: {"total":"read"}, read | rule | memory. A field a person wrote is in `touched`.
  origin TEXT NOT NULL DEFAULT '{}',
  touched TEXT NOT NULL DEFAULT '[]',
  unsure TEXT NOT NULL DEFAULT '[]',
  -- What the reading had to say, as reasons for the person.
  notes TEXT NOT NULL DEFAULT '[]',
  -- What the rules found the last time, for the list.
  result TEXT NOT NULL DEFAULT 'none',
  reasons TEXT NOT NULL DEFAULT '[]',
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  revs TEXT NOT NULL DEFAULT '{}',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX invoices_order ON invoices (order_id);
CREATE INDEX invoices_twin ON invoices (supplier_id, number_key);
CREATE INDEX invoices_alike ON invoices (supplier_id, issued, total);

CREATE TABLE invoice_lines (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  invoice_id INTEGER NOT NULL REFERENCES invoices (id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  part_no TEXT NOT NULL DEFAULT '',
  qty TEXT,
  unit TEXT NOT NULL DEFAULT '',
  price TEXT,
  discount INTEGER,
  amount INTEGER,
  order_line_id INTEGER REFERENCES order_lines (id) ON DELETE SET NULL,
  -- 1: a person chose the order line, or that there is none.
  hand INTEGER NOT NULL DEFAULT 0,
  ship TEXT NOT NULL DEFAULT '',
  voyage TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT '',
  origin TEXT NOT NULL DEFAULT '',
  unsure TEXT NOT NULL DEFAULT '[]',
  -- What AI suggests. It counts for nothing until a person takes it.
  maybe_line INTEGER,
  maybe_why TEXT NOT NULL DEFAULT '',
  maybe_kind TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX invoice_lines_invoice ON invoice_lines (invoice_id, n);
CREATE INDEX invoice_lines_order ON invoice_lines (order_line_id);
CREATE INDEX invoice_lines_kind ON invoice_lines (kind) WHERE kind <> '';

CREATE TABLE files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  -- invoice | extra | order | note
  what TEXT NOT NULL,
  invoice_id INTEGER REFERENCES invoices (id) ON DELETE CASCADE,
  order_id INTEGER REFERENCES orders (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  -- pdf | image | text | sheet | doc
  type TEXT NOT NULL,
  sha TEXT NOT NULL DEFAULT '',
  -- Inside the data folder. Empty for `doc`, which is drawn from `text`.
  path TEXT NOT NULL DEFAULT '',
  text TEXT NOT NULL DEFAULT '',
  pages INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_sha ON files (sha);

CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  invoice_id INTEGER NOT NULL REFERENCES invoices (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  -- me | assistant | plugin
  who TEXT NOT NULL,
  what TEXT NOT NULL,
  field TEXT NOT NULL DEFAULT '',
  was TEXT NOT NULL DEFAULT '',
  now TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX events_invoice ON events (invoice_id, id);
