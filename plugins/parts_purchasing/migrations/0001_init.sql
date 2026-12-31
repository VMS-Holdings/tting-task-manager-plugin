-- Quantities are thousandths, prices ten-thousandths, amounts the smallest unit of their currency, percents ten-thousandths of one
-- percent, exchange rates ten-billionths. Days are YYYY-MM-DD. `ver` counts the changes of a row, `sample` marks made-up ones.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE prefs (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE ships (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE UNIQUE, imo TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  hidden INTEGER NOT NULL DEFAULT 0, ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE places (
  id INTEGER PRIMARY KEY, ship_id INTEGER NOT NULL REFERENCES ships(id) ON DELETE CASCADE, name TEXT NOT NULL COLLATE NOCASE,
  UNIQUE (ship_id, name)
) STRICT;
CREATE TABLE parts (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, number TEXT NOT NULL DEFAULT '', number_kind TEXT NOT NULL DEFAULT 'own',
  spec TEXT NOT NULL DEFAULT '', maker TEXT NOT NULL DEFAULT '', gear TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
  serial TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL, class TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  min INTEGER, max INTEGER, lead_days INTEGER, weight TEXT NOT NULL DEFAULT 'normal', hazard INTEGER NOT NULL DEFAULT 0,
  hidden INTEGER NOT NULL DEFAULT 0, from_plugin TEXT, from_id TEXT, ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX parts_name ON parts (name);
CREATE INDEX parts_number ON parts (number);
CREATE TABLE stock (
  part_id INTEGER NOT NULL REFERENCES parts(id) ON DELETE CASCADE, ship_id INTEGER NOT NULL REFERENCES ships(id) ON DELETE CASCADE,
  qty INTEGER NOT NULL DEFAULT 0 CHECK (qty >= 0), min INTEGER, max INTEGER,
  place_id INTEGER REFERENCES places(id) ON DELETE SET NULL, memo TEXT NOT NULL DEFAULT '', unit_check INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (part_id, ship_id)
) STRICT;
CREATE INDEX stock_ship ON stock (ship_id);
CREATE TABLE moves (
  id INTEGER PRIMARY KEY, part_id INTEGER NOT NULL REFERENCES parts(id) ON DELETE CASCADE,
  ship_id INTEGER NOT NULL REFERENCES ships(id) ON DELETE CASCADE, date TEXT NOT NULL, delta INTEGER NOT NULL, left_qty INTEGER NOT NULL,
  kind TEXT NOT NULL, used_for TEXT NOT NULL DEFAULT '', reason TEXT NOT NULL DEFAULT '', order_id INTEGER, delivery_line_id INTEGER,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX moves_of ON moves (part_id, ship_id, id);

CREATE TABLE suppliers (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE UNIQUE, contact TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '', currency TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '', hidden INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE ratings (
  id INTEGER PRIMARY KEY, supplier_id INTEGER NOT NULL REFERENCES suppliers(id) ON DELETE CASCADE, stars INTEGER NOT NULL,
  reason TEXT NOT NULL DEFAULT '', date TEXT NOT NULL
) STRICT;
CREATE INDEX ratings_of ON ratings (supplier_id);

-- What one request led to. Stays when its documents are deleted, so that a number is never given twice.
CREATE TABLE cases (
  id INTEGER PRIMARY KEY, year INTEGER NOT NULL, seq INTEGER NOT NULL, ship_id INTEGER NOT NULL REFERENCES ships(id),
  requests INTEGER NOT NULL DEFAULT 0, quote_requests INTEGER NOT NULL DEFAULT 0, orders INTEGER NOT NULL DEFAULT 0,
  closed_on TEXT, sample INTEGER NOT NULL DEFAULT 0, UNIQUE (year, seq)
) STRICT;

CREATE TABLE requests (
  id INTEGER PRIMARY KEY, case_id INTEGER NOT NULL REFERENCES cases(id), number TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'general', class TEXT NOT NULL DEFAULT '', requester TEXT NOT NULL DEFAULT '', date TEXT NOT NULL,
  needed TEXT, urgency TEXT NOT NULL DEFAULT 'normal', reason TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft', approved_by TEXT NOT NULL DEFAULT '', approved_on TEXT, returned_reason TEXT NOT NULL DEFAULT '',
  waiting_since TEXT, ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX requests_case ON requests (case_id);
CREATE INDEX requests_state ON requests (state, date);
CREATE TABLE request_lines (
  id INTEGER PRIMARY KEY, request_id INTEGER NOT NULL REFERENCES requests(id) ON DELETE CASCADE, no INTEGER NOT NULL,
  part_id INTEGER REFERENCES parts(id) ON DELETE SET NULL, number TEXT NOT NULL DEFAULT '', number_kind TEXT NOT NULL DEFAULT 'own',
  name TEXT NOT NULL, spec TEXT NOT NULL DEFAULT '', maker TEXT NOT NULL DEFAULT '', gear TEXT NOT NULL DEFAULT '',
  model TEXT NOT NULL DEFAULT '', serial TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL, qty INTEGER NOT NULL,
  memo TEXT NOT NULL DEFAULT '', hazard INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX request_lines_of ON request_lines (request_id, no);
CREATE INDEX request_lines_part ON request_lines (part_id);

CREATE TABLE quote_requests (
  id INTEGER PRIMARY KEY, case_id INTEGER NOT NULL REFERENCES cases(id), request_id INTEGER REFERENCES requests(id) ON DELETE SET NULL,
  number TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '', date TEXT NOT NULL, reply_by TEXT, needed TEXT, port TEXT NOT NULL DEFAULT '',
  eta TEXT, etd TEXT, terms TEXT NOT NULL DEFAULT '', terms_place TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft', sent_on TEXT, base TEXT NOT NULL, ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX quote_requests_case ON quote_requests (case_id);
CREATE INDEX quote_requests_state ON quote_requests (state, date);
CREATE TABLE quote_request_lines (
  id INTEGER PRIMARY KEY, quote_request_id INTEGER NOT NULL REFERENCES quote_requests(id) ON DELETE CASCADE, no INTEGER NOT NULL,
  request_line_id INTEGER, part_id INTEGER REFERENCES parts(id) ON DELETE SET NULL, number TEXT NOT NULL DEFAULT '',
  number_kind TEXT NOT NULL DEFAULT 'own', name TEXT NOT NULL, spec TEXT NOT NULL DEFAULT '', maker TEXT NOT NULL DEFAULT '',
  gear TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '', serial TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL,
  qty INTEGER NOT NULL, memo TEXT NOT NULL DEFAULT '', hazard INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX quote_request_lines_of ON quote_request_lines (quote_request_id, no);
CREATE TABLE asked (
  id INTEGER PRIMARY KEY, quote_request_id INTEGER NOT NULL REFERENCES quote_requests(id) ON DELETE CASCADE,
  supplier_id INTEGER NOT NULL REFERENCES suppliers(id), seq INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'none',
  decline_reason TEXT NOT NULL DEFAULT '', decline_note TEXT NOT NULL DEFAULT '', hidden INTEGER NOT NULL DEFAULT 0, state_on TEXT,
  UNIQUE (quote_request_id, supplier_id)
) STRICT;
CREATE INDEX asked_supplier ON asked (supplier_id);
CREATE TABLE rates (
  quote_request_id INTEGER NOT NULL REFERENCES quote_requests(id) ON DELETE CASCADE, currency TEXT NOT NULL, rate INTEGER NOT NULL,
  date TEXT NOT NULL, by_hand INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (quote_request_id, currency)
) STRICT;
CREATE TABLE quotes (
  id INTEGER PRIMARY KEY, asked_id INTEGER NOT NULL REFERENCES asked(id) ON DELETE CASCADE, old INTEGER NOT NULL DEFAULT 0,
  number TEXT NOT NULL DEFAULT '', date TEXT NOT NULL, currency TEXT NOT NULL, discount INTEGER, discount_pct INTEGER,
  packing INTEGER NOT NULL DEFAULT 0, freight INTEGER NOT NULL DEFAULT 0, extras TEXT NOT NULL DEFAULT '[]', valid_until TEXT,
  payment TEXT NOT NULL DEFAULT '', terms TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '',
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX quotes_of ON quotes (asked_id, old);
CREATE TABLE quote_lines (
  id INTEGER PRIMARY KEY, quote_id INTEGER NOT NULL REFERENCES quotes(id) ON DELETE CASCADE, line_id INTEGER, price INTEGER,
  discount INTEGER, discount_pct INTEGER, qty INTEGER NOT NULL, unit TEXT NOT NULL, days INTEGER, quality TEXT NOT NULL DEFAULT 'unknown',
  number TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '', declined TEXT NOT NULL DEFAULT '',
  decline_note TEXT NOT NULL DEFAULT '', was TEXT NOT NULL DEFAULT '[]'
) STRICT;
CREATE INDEX quote_lines_of ON quote_lines (quote_id);

CREATE TABLE orders (
  id INTEGER PRIMARY KEY, case_id INTEGER NOT NULL REFERENCES cases(id), request_id INTEGER, quote_request_id INTEGER, asked_id INTEGER,
  replaces_id INTEGER, before_state TEXT NOT NULL DEFAULT '', number TEXT NOT NULL UNIQUE, supplier_id INTEGER REFERENCES suppliers(id),
  title TEXT NOT NULL DEFAULT '', date TEXT NOT NULL, due TEXT, lead_days INTEGER, payment TEXT NOT NULL DEFAULT '',
  contact TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '', port TEXT NOT NULL DEFAULT '', eta TEXT, etd TEXT,
  terms TEXT NOT NULL DEFAULT '', terms_place TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '', currency TEXT NOT NULL,
  discount INTEGER, discount_pct INTEGER, packing INTEGER NOT NULL DEFAULT 0, freight INTEGER NOT NULL DEFAULT 0,
  extras TEXT NOT NULL DEFAULT '[]', total INTEGER NOT NULL DEFAULT 0, base TEXT NOT NULL, rate INTEGER, rate_date TEXT,
  state TEXT NOT NULL DEFAULT 'draft', record_only INTEGER NOT NULL DEFAULT 0, approved_by TEXT NOT NULL DEFAULT '', approved_on TEXT,
  sent_on TEXT, answered_on TEXT, answer TEXT NOT NULL DEFAULT '{}', ver INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0,
  -- Kept with every change of the order or its deliveries, so that lists need not count: the total in `base`, what has come ('',
  -- arrived, partly, all), whether something is still to come, and how many corrected orders it was given.
  total_base INTEGER, got TEXT NOT NULL DEFAULT '', open_left INTEGER NOT NULL DEFAULT 1, revised INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX orders_case ON orders (case_id);
CREATE INDEX orders_state ON orders (state, date);
CREATE INDEX orders_supplier ON orders (supplier_id, date);
CREATE INDEX orders_quotes ON orders (quote_request_id, state);
CREATE TABLE order_lines (
  id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE, no INTEGER NOT NULL, request_line_id INTEGER,
  quote_line_id INTEGER, part_id INTEGER REFERENCES parts(id) ON DELETE SET NULL, number TEXT NOT NULL DEFAULT '',
  number_kind TEXT NOT NULL DEFAULT 'own', name TEXT NOT NULL, spec TEXT NOT NULL DEFAULT '', maker TEXT NOT NULL DEFAULT '',
  gear TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '', serial TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL,
  qty INTEGER NOT NULL, memo TEXT NOT NULL DEFAULT '', hazard INTEGER NOT NULL DEFAULT 0, price INTEGER NOT NULL DEFAULT 0,
  discount INTEGER, discount_pct INTEGER, days INTEGER, quality TEXT NOT NULL DEFAULT 'unknown', given_up INTEGER NOT NULL DEFAULT 0,
  was TEXT NOT NULL DEFAULT '[]'
) STRICT;
CREATE INDEX order_lines_of ON order_lines (order_id, no);
CREATE INDEX order_lines_part ON order_lines (part_id);
CREATE INDEX order_lines_request ON order_lines (request_line_id);
CREATE TABLE progress (
  id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE, date TEXT NOT NULL, kind TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '', shipped_on TEXT, tracking TEXT NOT NULL DEFAULT '', tracking_url TEXT NOT NULL DEFAULT '', due TEXT,
  old_due TEXT, at INTEGER NOT NULL
) STRICT;
CREATE INDEX progress_of ON progress (order_id, id);

CREATE TABLE deliveries (
  id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL REFERENCES orders(id), no INTEGER NOT NULL, date TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'arrived', confirmed_on TEXT, memo TEXT NOT NULL DEFAULT '', ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX deliveries_of ON deliveries (order_id, no);
CREATE INDEX deliveries_state ON deliveries (state, date);
CREATE TABLE delivery_lines (
  id INTEGER PRIMARY KEY, delivery_id INTEGER NOT NULL REFERENCES deliveries(id) ON DELETE CASCADE, order_line_id INTEGER NOT NULL,
  asked INTEGER NOT NULL, returned INTEGER NOT NULL DEFAULT 0, missing INTEGER NOT NULL DEFAULT 0, received INTEGER NOT NULL,
  damaged INTEGER NOT NULL DEFAULT 0, to_stock INTEGER NOT NULL DEFAULT 1, make_part INTEGER NOT NULL DEFAULT 0, stock_qty INTEGER,
  place_id INTEGER REFERENCES places(id) ON DELETE SET NULL, memo TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX delivery_lines_of ON delivery_lines (delivery_id);
CREATE INDEX delivery_lines_order ON delivery_lines (order_line_id);

CREATE TABLE files (
  id INTEGER PRIMARY KEY, owner TEXT NOT NULL, owner_id INTEGER NOT NULL, line_id INTEGER, name TEXT NOT NULL, kind TEXT NOT NULL,
  size INTEGER NOT NULL, path TEXT NOT NULL, at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_of ON files (owner, owner_id);
-- What was just deleted, until its time to be taken back is over.
CREATE TABLE removed (token TEXT PRIMARY KEY, body TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
