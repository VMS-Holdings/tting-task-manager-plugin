-- Times are milliseconds since 1970 in UTC. Days are text, YYYY-MM-DD, in this computer's time zone.
-- Quantities are whole hundredths, unit prices whole ten-thousandths of the currency's main unit, amounts whole smallest units,
-- readings whole ten-thousandths. Columns that hold several ids are JSON arrays.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE numbers (kind TEXT PRIMARY KEY, last INTEGER NOT NULL) STRICT;

-- What the person picks from: list is people, locations, vendors, categories, part_types, asset_types or reasons.
CREATE TABLE names (
  id INTEGER PRIMARY KEY, list TEXT NOT NULL, name TEXT NOT NULL,
  team INTEGER NOT NULL DEFAULT 0, team_id INTEGER, contact TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  mail TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', critical INTEGER NOT NULL DEFAULT 0,
  origin TEXT, origin_id TEXT, seq INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX names_list ON names (list, name);
CREATE UNIQUE INDEX names_origin ON names (origin, origin_id) WHERE origin IS NOT NULL;

-- Causes of a breakdown: a category (parent_id is null) and under it problem, failure, cause and remedy.
CREATE TABLE cause_choices (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES cause_choices (id) ON DELETE CASCADE, kind TEXT NOT NULL, name TEXT NOT NULL, seq INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE assets (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, name TEXT NOT NULL, code TEXT NOT NULL UNIQUE, about TEXT NOT NULL DEFAULT '',
  location_id INTEGER, criticality TEXT NOT NULL DEFAULT 'normal', serial TEXT NOT NULL DEFAULT '', year INTEGER,
  maker TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '', types TEXT NOT NULL DEFAULT '[]', assignees TEXT NOT NULL DEFAULT '[]',
  vendor_id INTEGER, parent_id INTEGER, art TEXT NOT NULL DEFAULT '', simple_fixes INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL, updated INTEGER NOT NULL, deleted INTEGER, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE asset_status (
  id INTEGER PRIMARY KEY, asset_id INTEGER NOT NULL, state TEXT NOT NULL, planned INTEGER, reason_id INTEGER, reason TEXT NOT NULL DEFAULT '',
  since INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '', by_id INTEGER, created INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  UNIQUE (asset_id, since)
) STRICT;

CREATE TABLE requests (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, number INTEGER NOT NULL UNIQUE, title TEXT NOT NULL, about TEXT NOT NULL DEFAULT '',
  priority TEXT NOT NULL DEFAULT 'none', asset_id INTEGER, location_id INTEGER, person_id INTEGER, contact TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending', work_id INTEGER, reviewer_id INTEGER, reason TEXT NOT NULL DEFAULT '', read INTEGER NOT NULL DEFAULT 0,
  rule_id INTEGER, created INTEGER NOT NULL, updated INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX requests_asset ON requests (asset_id);

CREATE TABLE works (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, number INTEGER NOT NULL UNIQUE, title TEXT NOT NULL, about TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'open', priority TEXT NOT NULL DEFAULT 'none', kind TEXT NOT NULL DEFAULT 'reactive',
  asset_id INTEGER, location_id INTEGER, assignees TEXT NOT NULL DEFAULT '[]', estimate INTEGER, start INTEGER, due INTEGER, due_time INTEGER NOT NULL DEFAULT 0,
  categories TEXT NOT NULL DEFAULT '[]', vendor_id INTEGER, by_id INTEGER, alert_id INTEGER, rule_id INTEGER,
  started INTEGER, done INTEGER, done_by INTEGER, reason TEXT NOT NULL DEFAULT '', diagnosis TEXT NOT NULL DEFAULT '', repair TEXT NOT NULL DEFAULT '', trouble TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL, updated INTEGER NOT NULL, deleted INTEGER, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX works_asset ON works (asset_id);
CREATE TABLE work_parts (
  id INTEGER PRIMARY KEY, work_id INTEGER NOT NULL, part_id INTEGER NOT NULL, qty INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'assigned',
  price INTEGER, issued INTEGER, issued_price INTEGER
) STRICT;
CREATE INDEX work_parts_work ON work_parts (work_id);
CREATE INDEX work_parts_part ON work_parts (part_id);
CREATE TABLE work_times (id INTEGER PRIMARY KEY, work_id INTEGER NOT NULL, kind TEXT NOT NULL, minutes INTEGER NOT NULL, rate INTEGER, person_id INTEGER, about TEXT NOT NULL DEFAULT '', day TEXT NOT NULL) STRICT;
CREATE INDEX work_times_work ON work_times (work_id);
CREATE TABLE work_costs (id INTEGER PRIMARY KEY, work_id INTEGER NOT NULL, kind TEXT NOT NULL, amount INTEGER NOT NULL, person_id INTEGER, about TEXT NOT NULL DEFAULT '') STRICT;
CREATE INDEX work_costs_work ON work_costs (work_id);

-- Comments (what is 'comment') and what changed. data holds {field, from, to} or the values of a sentence.
CREATE TABLE story (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, of_id INTEGER NOT NULL, what TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', data TEXT NOT NULL DEFAULT '{}',
  by_id INTEGER, at INTEGER NOT NULL, edited INTEGER
) STRICT;
CREATE INDEX story_of ON story (kind, of_id, at);

CREATE TABLE causes (
  id INTEGER PRIMARY KEY, asset_id INTEGER NOT NULL, work_id INTEGER, category TEXT NOT NULL, problems TEXT NOT NULL DEFAULT '[]', failures TEXT NOT NULL DEFAULT '[]',
  causes TEXT NOT NULL DEFAULT '[]', remedies TEXT NOT NULL DEFAULT '[]', note TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE parts (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, name TEXT NOT NULL, code TEXT NOT NULL DEFAULT '', about TEXT NOT NULL DEFAULT '', price INTEGER,
  types TEXT NOT NULL DEFAULT '[]', location_id INTEGER NOT NULL, bin TEXT NOT NULL DEFAULT '', stock INTEGER NOT NULL DEFAULT 0, low INTEGER, high INTEGER,
  assets TEXT NOT NULL DEFAULT '[]', vendor_id INTEGER, vendor_code TEXT NOT NULL DEFAULT '', lead INTEGER, unit TEXT NOT NULL DEFAULT '', art TEXT NOT NULL DEFAULT '',
  origin TEXT, origin_id TEXT, created INTEGER NOT NULL, updated INTEGER NOT NULL, deleted INTEGER, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX parts_origin ON parts (origin, origin_id) WHERE origin IS NOT NULL;
-- why: work, order, restock, take, edit, import, start or back. stock is always the sum of delta.
CREATE TABLE stock_log (
  id INTEGER PRIMARY KEY, part_id INTEGER NOT NULL, at INTEGER NOT NULL, delta INTEGER NOT NULL, stock INTEGER NOT NULL, why TEXT NOT NULL,
  ref_id INTEGER, price INTEGER, note TEXT NOT NULL DEFAULT '', sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX stock_log_part ON stock_log (part_id, at);

CREATE TABLE orders (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, number TEXT NOT NULL UNIQUE, vendor_id INTEGER, due TEXT, note TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'waiting', approved INTEGER, done INTEGER, reason TEXT NOT NULL DEFAULT '', extras TEXT NOT NULL DEFAULT '[]',
  created INTEGER NOT NULL, updated INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE order_items (id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL, seq INTEGER NOT NULL, part_id INTEGER, name TEXT NOT NULL DEFAULT '', vendor_code TEXT NOT NULL DEFAULT '', qty INTEGER NOT NULL, price INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE INDEX order_items_order ON order_items (order_id);
CREATE INDEX order_items_part ON order_items (part_id);
CREATE TABLE receipts (id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL, at INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '') STRICT;
CREATE TABLE receipt_items (id INTEGER PRIMARY KEY, receipt_id INTEGER NOT NULL, item_id INTEGER NOT NULL, qty INTEGER NOT NULL, price INTEGER NOT NULL) STRICT;

CREATE TABLE meters (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, name TEXT NOT NULL, unit TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'gauge', asset_id INTEGER, location_id INTEGER,
  every TEXT NOT NULL DEFAULT 'none', every_n INTEGER NOT NULL DEFAULT 1, warn INTEGER, alarm INTEGER, side TEXT NOT NULL DEFAULT 'high',
  watch INTEGER NOT NULL DEFAULT 1, learn_from INTEGER, hush TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, updated INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE readings (id INTEGER PRIMARY KEY, meter_id INTEGER NOT NULL, at INTEGER NOT NULL, value INTEGER NOT NULL, places INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0, UNIQUE (meter_id, at)) STRICT;
CREATE TABLE rules (
  id INTEGER PRIMARY KEY, meter_id INTEGER NOT NULL, test TEXT NOT NULL, value INTEGER NOT NULL, times TEXT NOT NULL DEFAULT 'crossing', n INTEGER NOT NULL DEFAULT 1, m INTEGER NOT NULL DEFAULT 1,
  minutes INTEGER NOT NULL DEFAULT 0, base INTEGER, act TEXT NOT NULL, priority TEXT NOT NULL DEFAULT 'none', only_after INTEGER NOT NULL DEFAULT 1, active INTEGER NOT NULL DEFAULT 1,
  held INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE rule_log (id INTEGER PRIMARY KEY, rule_id INTEGER NOT NULL, at INTEGER NOT NULL, value INTEGER NOT NULL, outcome TEXT NOT NULL, made_kind TEXT, made_id INTEGER) STRICT;

CREATE TABLE alerts (
  id INTEGER PRIMARY KEY, version INTEGER NOT NULL DEFAULT 1, meter_id INTEGER NOT NULL, asset_id INTEGER, status TEXT NOT NULL DEFAULT 'review', observed TEXT NOT NULL DEFAULT '', todo TEXT NOT NULL DEFAULT '',
  written TEXT NOT NULL DEFAULT '', reason TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', work_id INTEGER, normal_days INTEGER NOT NULL DEFAULT 0, last_day TEXT, checked_from INTEGER,
  created INTEGER NOT NULL, updated INTEGER NOT NULL, closed INTEGER, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
-- Each meter that is unusual within one alert. m and s are what was usual when it was found.
CREATE TABLE alert_finds (id INTEGER PRIMARY KEY, alert_id INTEGER NOT NULL, meter_id INTEGER NOT NULL, kinds TEXT NOT NULL, high INTEGER NOT NULL, m REAL NOT NULL, s REAL NOT NULL, since INTEGER NOT NULL, until INTEGER, value INTEGER NOT NULL) STRICT;

CREATE TABLE files (
  id INTEGER PRIMARY KEY, kind TEXT, of_id INTEGER, name TEXT NOT NULL, mime TEXT NOT NULL, size INTEGER NOT NULL, path TEXT NOT NULL, thumb TEXT, pages TEXT, readable INTEGER,
  seq INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL
) STRICT;
CREATE INDEX files_of ON files (kind, of_id);

CREATE TABLE views (id INTEGER PRIMARY KEY, name TEXT NOT NULL, filter TEXT NOT NULL) STRICT;
-- Notices already given, so that one thing is told once.
CREATE TABLE told (key TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT;
