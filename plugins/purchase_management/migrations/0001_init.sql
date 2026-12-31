-- Quantities are in thousandths of a unit, prices in ten-thousandths of the currency's usual unit, amounts in its smallest unit,
-- rates in hundredths of a percent, days as YYYY-MM-DD ('' when there is none) and moments in milliseconds since 1970 (UTC).
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE vendors (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  contact TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  tax_id TEXT NOT NULL DEFAULT '',
  -- '' · now · days:30 · month_end · next_month_end · next_month_day:10
  terms TEXT NOT NULL DEFAULT '',
  remind INTEGER NOT NULL DEFAULT 1,
  remind_days INTEGER NOT NULL DEFAULT 1,
  sug_basis TEXT NOT NULL DEFAULT 'd30',
  sug_days INTEGER NOT NULL DEFAULT 7,
  sug_pct INTEGER NOT NULL DEFAULT 100,
  note TEXT NOT NULL DEFAULT '',
  hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX vendors_name ON vendors (name);

CREATE TABLE items (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  code TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT '',
  unit TEXT NOT NULL DEFAULT '',
  cost INTEGER,
  tax INTEGER NOT NULL DEFAULT 0,
  billing TEXT NOT NULL DEFAULT 'received' CHECK (billing IN ('received', 'ordered')),
  vendor_id INTEGER REFERENCES vendors (id) ON DELETE SET NULL,
  order_text TEXT NOT NULL DEFAULT '',
  hidden INTEGER NOT NULL DEFAULT 0,
  -- The same item in the inventory plugin, and the last stock it told.
  other_id TEXT,
  other_stock INTEGER,
  other_day TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX items_name ON items (name);
CREATE UNIQUE INDEX items_code ON items (code) WHERE code <> '';
CREATE UNIQUE INDEX items_other ON items (other_id) WHERE other_id IS NOT NULL;

CREATE TABLE prices (
  id INTEGER PRIMARY KEY,
  vendor_id INTEGER NOT NULL REFERENCES vendors (id) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  vendor_code TEXT NOT NULL DEFAULT '',
  min_qty INTEGER NOT NULL DEFAULT 0,
  price INTEGER NOT NULL,
  discount INTEGER NOT NULL DEFAULT 0,
  lead_days INTEGER NOT NULL DEFAULT 0,
  from_day TEXT NOT NULL DEFAULT '',
  to_day TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX prices_item ON prices (item_id, vendor_id);
CREATE INDEX prices_vendor ON prices (vendor_id);

CREATE TABLE rules (
  item_id INTEGER PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
  min_qty INTEGER NOT NULL DEFAULT 0,
  max_qty INTEGER NOT NULL DEFAULT 0,
  multiple INTEGER NOT NULL DEFAULT 0,
  auto INTEGER NOT NULL DEFAULT 0,
  snoozed_to TEXT NOT NULL DEFAULT '',
  -- A basis of the suggestion, or 'own' for a demand the person wrote.
  basis TEXT NOT NULL DEFAULT 'd30',
  pct INTEGER NOT NULL DEFAULT 100,
  daily INTEGER NOT NULL DEFAULT 0,
  min_days INTEGER NOT NULL DEFAULT 7,
  gap_days INTEGER NOT NULL DEFAULT 14
) STRICT;

CREATE TABLE moves (
  id INTEGER PRIMARY KEY,
  item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  qty INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('start', 'receipt', 'return', 'use', 'count')),
  receipt_line_id INTEGER,
  note TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX moves_item ON moves (item_id, day, kind, qty);
CREATE INDEX moves_line ON moves (receipt_line_id) WHERE receipt_line_id IS NOT NULL;

-- net, tax and total of a document are counted from its lines on every change, so that a long list can be sorted and added up.
CREATE TABLE orders (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE,
  vendor_id INTEGER NOT NULL REFERENCES vendors (id),
  vendor_ref TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft' CHECK (state IN ('draft', 'sent', 'approval', 'order', 'cancelled')),
  deadline TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  sent_at INTEGER,
  confirmed_at INTEGER,
  confirmed_day TEXT NOT NULL DEFAULT '',
  arrival TEXT NOT NULL DEFAULT '',
  ship_to TEXT NOT NULL DEFAULT '',
  terms TEXT NOT NULL DEFAULT '',
  buyer TEXT NOT NULL DEFAULT '',
  star INTEGER NOT NULL DEFAULT 0,
  ack_day TEXT NOT NULL DEFAULT '',
  approved_by TEXT NOT NULL DEFAULT '',
  approved_at INTEGER,
  locked INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  origin TEXT NOT NULL DEFAULT '',
  auto INTEGER NOT NULL DEFAULT 0,
  net INTEGER NOT NULL DEFAULT 0,
  tax INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 0,
  -- none · part · all · closed (the rest will not come), '' before it is confirmed
  received TEXT NOT NULL DEFAULT '',
  -- nothing · waiting · all, '' before it is confirmed
  billed TEXT NOT NULL DEFAULT '',
  -- The day of the open receipt.
  due TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX orders_vendor ON orders (vendor_id, state);
CREATE INDEX orders_state ON orders (state, deadline);
CREATE INDEX orders_confirmed ON orders (confirmed_day);

CREATE TABLE order_lines (
  id INTEGER PRIMARY KEY,
  order_id INTEGER NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('item', 'section', 'note')),
  pos INTEGER NOT NULL,
  item_id INTEGER REFERENCES items (id),
  -- Copied from the item when it is put in: a later change of the item leaves old documents as they were.
  name TEXT NOT NULL DEFAULT '',
  code TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  billing TEXT NOT NULL DEFAULT 'received',
  qty INTEGER NOT NULL DEFAULT 0,
  unit TEXT NOT NULL DEFAULT '',
  price INTEGER NOT NULL DEFAULT 0,
  own_price INTEGER NOT NULL DEFAULT 0,
  discount INTEGER NOT NULL DEFAULT 0,
  own_discount INTEGER NOT NULL DEFAULT 0,
  tax INTEGER NOT NULL DEFAULT 0,
  arrival TEXT NOT NULL DEFAULT '',
  own_arrival INTEGER NOT NULL DEFAULT 0,
  -- The day first agreed on, kept when the order is confirmed.
  promised TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX order_lines_order ON order_lines (order_id, pos);
CREATE INDEX order_lines_item ON order_lines (item_id);

CREATE TABLE receipts (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE,
  order_id INTEGER NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
  kind TEXT NOT NULL DEFAULT 'in' CHECK (kind IN ('in', 'return')),
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'cancelled')),
  due TEXT NOT NULL DEFAULT '',
  done_day TEXT NOT NULL DEFAULT '',
  from_id INTEGER REFERENCES receipts (id) ON DELETE SET NULL,
  closed INTEGER NOT NULL DEFAULT 0,
  reason TEXT NOT NULL DEFAULT '',
  -- Of a return: the same goods come once more.
  again INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX receipts_order ON receipts (order_id, state);
CREATE INDEX receipts_state ON receipts (state, due);
CREATE UNIQUE INDEX receipts_one_open ON receipts (order_id) WHERE state = 'open';

CREATE TABLE receipt_lines (
  id INTEGER PRIMARY KEY,
  receipt_id INTEGER NOT NULL REFERENCES receipts (id) ON DELETE CASCADE,
  order_line_id INTEGER NOT NULL REFERENCES order_lines (id) ON DELETE CASCADE,
  due_qty INTEGER NOT NULL,
  qty INTEGER NOT NULL,
  -- The quantity was read from a delivery note and nobody has touched it since.
  read INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX receipt_lines_receipt ON receipt_lines (receipt_id);
CREATE INDEX receipt_lines_line ON receipt_lines (order_line_id);

CREATE TABLE bills (
  id INTEGER PRIMARY KEY,
  -- '' until it is posted for the first time.
  number TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'bill' CHECK (kind IN ('bill', 'refund')),
  vendor_id INTEGER NOT NULL REFERENCES vendors (id),
  vendor_ref TEXT NOT NULL DEFAULT '',
  day TEXT NOT NULL DEFAULT '',
  due TEXT NOT NULL DEFAULT '',
  own_due INTEGER NOT NULL DEFAULT 0,
  terms TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft' CHECK (state IN ('draft', 'posted', 'cancelled')),
  -- {"1000": 1741}: the tax of a rate as the vendor's paper has it.
  tax_own TEXT NOT NULL DEFAULT '{}',
  source TEXT NOT NULL DEFAULT '',
  -- The total the vendor's paper names, when one was read.
  read_total INTEGER,
  note TEXT NOT NULL DEFAULT '',
  net INTEGER NOT NULL DEFAULT 0,
  tax INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 0,
  paid INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX bills_vendor ON bills (vendor_id, state);
CREATE INDEX bills_state ON bills (state, due);
CREATE UNIQUE INDEX bills_number ON bills (number) WHERE number <> '';

CREATE TABLE bill_lines (
  id INTEGER PRIMARY KEY,
  bill_id INTEGER NOT NULL REFERENCES bills (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  order_line_id INTEGER REFERENCES order_lines (id) ON DELETE SET NULL,
  item_id INTEGER REFERENCES items (id),
  name TEXT NOT NULL DEFAULT '',
  qty INTEGER NOT NULL DEFAULT 0,
  unit TEXT NOT NULL DEFAULT '',
  price INTEGER NOT NULL DEFAULT 0,
  discount INTEGER NOT NULL DEFAULT 0,
  tax INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX bill_lines_bill ON bill_lines (bill_id, pos);
CREATE INDEX bill_lines_line ON bill_lines (order_line_id) WHERE order_line_id IS NOT NULL;

CREATE TABLE payments (
  id INTEGER PRIMARY KEY,
  bill_id INTEGER NOT NULL REFERENCES bills (id) ON DELETE CASCADE,
  amount INTEGER NOT NULL CHECK (amount > 0),
  day TEXT NOT NULL,
  method TEXT NOT NULL DEFAULT 'transfer' CHECK (method IN ('transfer', 'card', 'cash', 'offset', 'other')),
  note TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX payments_bill ON payments (bill_id);

CREATE TABLE history (
  id INTEGER PRIMARY KEY,
  doc TEXT NOT NULL CHECK (doc IN ('order', 'receipt', 'bill')),
  doc_id INTEGER NOT NULL,
  at INTEGER NOT NULL,
  who TEXT NOT NULL CHECK (who IN ('me', 'ai', 'auto')),
  -- made · changed · undone · note
  kind TEXT NOT NULL,
  field TEXT NOT NULL DEFAULT '',
  was TEXT NOT NULL DEFAULT '',
  now TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX history_doc ON history (doc, doc_id, id);

CREATE TABLE drafts (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  target INTEGER,
  body TEXT NOT NULL,
  state TEXT NOT NULL,
  result TEXT NOT NULL DEFAULT 'null',
  at INTEGER NOT NULL
) STRICT;
