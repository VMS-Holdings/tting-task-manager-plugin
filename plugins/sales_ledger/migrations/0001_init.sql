-- Money is a whole number of the currency's smallest unit, quantities are thousandths, rates are hundredths of a percent.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE customers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  name_key TEXT NOT NULL UNIQUE,
  reg_no TEXT NOT NULL DEFAULT '',
  owner TEXT NOT NULL DEFAULT '',
  contact TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  payers TEXT NOT NULL DEFAULT '[]',
  term_kind TEXT NOT NULL DEFAULT 'days' CHECK (term_kind IN ('days', 'next_month_end')),
  term_days INTEGER NOT NULL DEFAULT 30,
  credit_limit INTEGER,
  discount INTEGER,
  opening INTEGER,
  opening_date TEXT,
  memo TEXT NOT NULL DEFAULT '',
  hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  draft_id INTEGER,
  edited INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  spec TEXT NOT NULL DEFAULT '',
  unit TEXT NOT NULL DEFAULT '',
  item_key TEXT NOT NULL UNIQUE,
  price INTEGER, -- millionths of the smallest unit
  no_tax INTEGER NOT NULL DEFAULT 0,
  hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  draft_id INTEGER,
  edited INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE sales (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  date TEXT NOT NULL,
  seq INTEGER NOT NULL,
  customer_id INTEGER NOT NULL REFERENCES customers (id),
  tax_mode TEXT NOT NULL CHECK (tax_mode IN ('excluded', 'included', 'none')),
  tax_rate INTEGER NOT NULL,
  due TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  origin_id INTEGER REFERENCES sales (id) ON DELETE SET NULL,
  is_return INTEGER NOT NULL DEFAULT 0,
  supply INTEGER NOT NULL,
  tax INTEGER NOT NULL,
  total INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  draft_id INTEGER,
  edited INTEGER NOT NULL DEFAULT 0,
  UNIQUE (date, seq)
);
CREATE INDEX sales_customer ON sales (customer_id, date);
CREATE INDEX sales_origin ON sales (origin_id);

CREATE TABLE sale_lines (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  sale_id INTEGER NOT NULL REFERENCES sales (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  item_id INTEGER REFERENCES items (id),
  name TEXT NOT NULL,
  spec TEXT NOT NULL DEFAULT '',
  unit TEXT NOT NULL DEFAULT '',
  qty INTEGER NOT NULL,
  price INTEGER NOT NULL, -- as in items
  no_tax INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  supply INTEGER NOT NULL,
  tax INTEGER NOT NULL,
  total INTEGER NOT NULL
);
CREATE INDEX sale_lines_sale ON sale_lines (sale_id, pos);
CREATE INDEX sale_lines_item ON sale_lines (item_id);

-- The last number given on a day, so the number of a deleted sale is not given again.
CREATE TABLE sale_numbers (date TEXT PRIMARY KEY, last INTEGER NOT NULL);

CREATE TABLE payments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  date TEXT NOT NULL,
  customer_id INTEGER NOT NULL REFERENCES customers (id),
  amount INTEGER NOT NULL,
  method TEXT NOT NULL CHECK (method IN ('bank', 'cash', 'card', 'other', 'adjust')),
  sale_id INTEGER REFERENCES sales (id) ON DELETE SET NULL,
  payer TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  draft_id INTEGER,
  edited INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX payments_customer ON payments (customer_id, date);

-- What was read from a text, before and after it goes into the ledger.
CREATE TABLE drafts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  text TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('reading', 'ready', 'applied', 'failed')),
  error TEXT,
  body TEXT NOT NULL DEFAULT '{}',
  made TEXT NOT NULL DEFAULT '{}',
  sample INTEGER NOT NULL DEFAULT 0,
  run TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL
);
