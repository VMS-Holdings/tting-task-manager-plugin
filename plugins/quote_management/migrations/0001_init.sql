CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- Amounts are whole numbers in the smallest unit of the company's one currency. `qty` and `price` are ten-thousandths of the usual
-- unit, percentages and tax rates thousandths of a percent. Days are YYYY-MM-DD, moments are milliseconds since 1970.

CREATE TABLE prefs (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE numbers (kind TEXT PRIMARY KEY, prefix TEXT NOT NULL, next INTEGER NOT NULL) STRICT;
CREATE TABLE used_numbers (kind TEXT NOT NULL, number TEXT NOT NULL, PRIMARY KEY (kind, number)) STRICT;

CREATE TABLE taxes (id INTEGER PRIMARY KEY, name TEXT NOT NULL, rate INTEGER NOT NULL, hidden INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE staff (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0, source_plugin TEXT, source_id TEXT) STRICT;
CREATE TABLE pay_methods (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE price_lists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, mode TEXT NOT NULL, percent INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1) STRICT;

CREATE TABLE customers (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL DEFAULT 'company', name TEXT NOT NULL DEFAULT '', company TEXT NOT NULL DEFAULT '', display TEXT NOT NULL,
  tax_no TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', mobile TEXT NOT NULL DEFAULT '',
  bill_to TEXT NOT NULL DEFAULT '', ship_to TEXT NOT NULL DEFAULT '', ship_same INTEGER NOT NULL DEFAULT 1,
  terms TEXT NOT NULL DEFAULT '', tax_id INTEGER REFERENCES taxes (id), price_list_id INTEGER REFERENCES price_lists (id) ON DELETE SET NULL,
  memo TEXT NOT NULL DEFAULT '', fields TEXT NOT NULL DEFAULT '{}', hidden INTEGER NOT NULL DEFAULT 0,
  source_plugin TEXT, source_id TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX customers_by_name ON customers (display COLLATE NOCASE);
CREATE TABLE contacts (id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers (id) ON DELETE CASCADE, pos INTEGER NOT NULL, name TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '') STRICT;
CREATE INDEX contacts_of ON contacts (customer_id);
-- `key` is the payer's name without spaces, brackets and company words: one name belongs to one customer.
CREATE TABLE payers (key TEXT PRIMARY KEY, name TEXT NOT NULL, customer_id INTEGER NOT NULL REFERENCES customers (id) ON DELETE CASCADE) STRICT;

CREATE TABLE items (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL DEFAULT 'goods', name TEXT NOT NULL, sku TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL DEFAULT '', price INTEGER NOT NULL,
  detail TEXT NOT NULL DEFAULT '', tax_id INTEGER REFERENCES taxes (id), fields TEXT NOT NULL DEFAULT '{}', hidden INTEGER NOT NULL DEFAULT 0,
  source_plugin TEXT, source_id TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX items_by_name ON items (name COLLATE NOCASE);
CREATE TABLE price_list_items (list_id INTEGER NOT NULL REFERENCES price_lists (id) ON DELETE CASCADE, item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE, price INTEGER NOT NULL, PRIMARY KEY (list_id, item_id)) STRICT;

CREATE TABLE recurring (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, customer_id INTEGER NOT NULL REFERENCES customers (id), every INTEGER NOT NULL, unit TEXT NOT NULL, start TEXT NOT NULL, until TEXT,
  status TEXT NOT NULL DEFAULT 'active', then_do TEXT NOT NULL DEFAULT 'draft', doc TEXT NOT NULL, next_round INTEGER NOT NULL DEFAULT 0,
  -- The field that kept an invoice from being made: the plugin paused it, not the person.
  stopped_by TEXT,
  sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;

-- Quotes, delivery notes and invoices. `status` is what the person set; what follows from dates and payments is worked out when read.
CREATE TABLE docs (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, number TEXT NOT NULL, customer_id INTEGER NOT NULL REFERENCES customers (id),
  -- The customer's name, number and addresses as they were when it was saved.
  who TEXT NOT NULL DEFAULT '{}', who_name TEXT NOT NULL DEFAULT '',
  date TEXT NOT NULL, due TEXT, terms TEXT NOT NULL DEFAULT '', ref TEXT NOT NULL DEFAULT '', order_no TEXT NOT NULL DEFAULT '',
  staff_id INTEGER REFERENCES staff (id), price_list_id INTEGER REFERENCES price_lists (id) ON DELETE SET NULL,
  tax_mode TEXT NOT NULL DEFAULT 'exclusive', tax_rounding TEXT NOT NULL DEFAULT 'half', tax_own INTEGER,
  discount_place TEXT NOT NULL DEFAULT 'line', discount_when TEXT NOT NULL DEFAULT 'before', discount_kind TEXT NOT NULL DEFAULT 'percent', discount INTEGER NOT NULL DEFAULT 0,
  shipping INTEGER NOT NULL DEFAULT 0, adjust_name TEXT NOT NULL DEFAULT '', adjust INTEGER NOT NULL DEFAULT 0, round_to INTEGER NOT NULL DEFAULT 0,
  notes TEXT NOT NULL DEFAULT '', terms_text TEXT NOT NULL DEFAULT '', fields TEXT NOT NULL DEFAULT '{}', currency TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'draft', sent_at INTEGER, mailed_at INTEGER, void_reason TEXT NOT NULL DEFAULT '',
  promise_date TEXT, promise_note TEXT NOT NULL DEFAULT '',
  lost_date TEXT, lost_reason TEXT NOT NULL DEFAULT '', lost INTEGER NOT NULL DEFAULT 0,
  subtotal INTEGER NOT NULL DEFAULT 0, discount_total INTEGER NOT NULL DEFAULT 0, tax_total INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL DEFAULT 0,
  -- The sum of `allocations`, kept in step with them in the same transaction.
  paid INTEGER NOT NULL DEFAULT 0,
  recurring_id INTEGER REFERENCES recurring (id) ON DELETE SET NULL,
  sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  UNIQUE (kind, number)
) STRICT;
CREATE INDEX docs_by_date ON docs (kind, date DESC, id DESC);
CREATE INDEX docs_of_customer ON docs (customer_id, kind, date DESC);
CREATE INDEX docs_open ON docs (due) WHERE kind = 'invoice' AND status = 'sent';
CREATE TABLE doc_lines (
  id INTEGER PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES docs (id) ON DELETE CASCADE, pos INTEGER NOT NULL, part INTEGER NOT NULL DEFAULT 0,
  item_id INTEGER REFERENCES items (id) ON DELETE SET NULL, name TEXT NOT NULL DEFAULT '', detail TEXT NOT NULL DEFAULT '', qty INTEGER NOT NULL DEFAULT 0, unit TEXT NOT NULL DEFAULT '', price INTEGER NOT NULL DEFAULT 0,
  -- The person typed the price: a change of the price list leaves it.
  price_own INTEGER NOT NULL DEFAULT 0,
  discount_kind TEXT NOT NULL DEFAULT 'percent', discount INTEGER NOT NULL DEFAULT 0, tax_id INTEGER, tax_name TEXT NOT NULL DEFAULT '', tax_rate INTEGER,
  amount INTEGER NOT NULL DEFAULT 0,
  -- The amount after its part of the discount on the whole document.
  net INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX doc_lines_of ON doc_lines (doc_id, pos);
CREATE INDEX doc_lines_item ON doc_lines (item_id);
CREATE INDEX doc_lines_name ON doc_lines (name COLLATE NOCASE);
CREATE TABLE doc_links (from_id INTEGER NOT NULL REFERENCES docs (id) ON DELETE CASCADE, to_id INTEGER NOT NULL REFERENCES docs (id) ON DELETE CASCADE, PRIMARY KEY (from_id, to_id)) STRICT;
CREATE INDEX doc_links_back ON doc_links (to_id);
CREATE TABLE recurring_runs (recurring_id INTEGER NOT NULL REFERENCES recurring (id) ON DELETE CASCADE, round INTEGER NOT NULL, date TEXT NOT NULL, doc_id INTEGER REFERENCES docs (id) ON DELETE SET NULL, PRIMARY KEY (recurring_id, round)) STRICT;

CREATE TABLE payments (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, customer_id INTEGER NOT NULL REFERENCES customers (id), amount INTEGER NOT NULL, fee INTEGER NOT NULL DEFAULT 0, withheld INTEGER NOT NULL DEFAULT 0,
  date TEXT NOT NULL, method_id INTEGER REFERENCES pay_methods (id), ref TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '', payer TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX payments_by_date ON payments (date DESC, id DESC);
CREATE INDEX payments_of_customer ON payments (customer_id, date DESC);
-- `credit`: taken later from what the customer had paid ahead.
CREATE TABLE allocations (id INTEGER PRIMARY KEY, payment_id INTEGER NOT NULL REFERENCES payments (id) ON DELETE CASCADE, invoice_id INTEGER NOT NULL REFERENCES docs (id), amount INTEGER NOT NULL, date TEXT NOT NULL, credit INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE INDEX allocations_of_payment ON allocations (payment_id);
CREATE INDEX allocations_of_invoice ON allocations (invoice_id);

-- `kind`: comment, written by the person, or event, written by the plugin. `owner`: doc, customer, payment.
CREATE TABLE comments (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, owner_id INTEGER NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL DEFAULT '', data TEXT NOT NULL DEFAULT '{}', at INTEGER NOT NULL) STRICT;
CREATE INDEX comments_of ON comments (owner, owner_id, at);
-- `owner`: doc, payment, logo, sign. `path` is under the data folder.
CREATE TABLE files (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, owner_id INTEGER NOT NULL DEFAULT 0, name TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL, at INTEGER NOT NULL) STRICT;
CREATE INDEX files_of ON files (owner, owner_id);
CREATE TABLE mails (
  id INTEGER PRIMARY KEY, what TEXT NOT NULL, doc_id INTEGER REFERENCES docs (id) ON DELETE SET NULL, customer_id INTEGER REFERENCES customers (id) ON DELETE SET NULL,
  recipients TEXT NOT NULL, subject TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', attach TEXT NOT NULL DEFAULT '[]', send_at INTEGER, status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL
) STRICT;
CREATE INDEX mails_waiting ON mails (send_at) WHERE status = 'scheduled';
CREATE INDEX mails_of_doc ON mails (doc_id);
CREATE INDEX mails_of_customer ON mails (customer_id, at DESC);
CREATE TABLE views (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, rules TEXT NOT NULL, columns TEXT NOT NULL DEFAULT '[]', UNIQUE (kind, name)) STRICT;
CREATE TABLE stars (kind TEXT NOT NULL, view TEXT NOT NULL, PRIMARY KEY (kind, view)) STRICT;
CREATE TABLE recent (owner TEXT NOT NULL, owner_id INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (owner, owner_id)) STRICT;
CREATE TABLE undo (token TEXT PRIMARY KEY, at INTEGER NOT NULL, data TEXT NOT NULL) STRICT;
