-- Units: length in nm, volume in 1/1000 mm³, area in 1/1000 mm², time in 1/100 s (_cs), rates in 1/100 % (_bp), prices a person
-- types in 1/10000 of the currency's usual unit (_e4), amounts that are computed in its smallest unit. `at` is ms since 1970.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE materials (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  family TEXT NOT NULL DEFAULT '',
  density REAL,
  price_e4 INTEGER,
  per TEXT NOT NULL DEFAULT 'kg' CHECK (per IN ('kg', 'cm3')),
  currency TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE processes (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  yield_bp INTEGER NOT NULL DEFAULT 10000,
  -- [{name, place, setup_cs, run_cs, setup_rate_e4, run_rate_e4, min_e4, piece_e4, …}]
  operations TEXT NOT NULL DEFAULT '[]',
  -- [{name, scope, mode, bp}]
  prices TEXT NOT NULL DEFAULT '[]',
  currency TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE parts (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL DEFAULT '',
  revision TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL DEFAULT '',
  customer TEXT NOT NULL DEFAULT '',
  -- {"plugin": "customer_management", "id": "…"} when the name was taken from there
  customer_ref TEXT,
  quote_number TEXT NOT NULL DEFAULT '',
  assignee TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'active', 'hold', 'done', 'no_quote')),
  status_before TEXT,
  source TEXT NOT NULL DEFAULT 'blank' CHECK (source IN ('drawing', 'blank', 'history', 'import')),
  material_id INTEGER REFERENCES materials (id) ON DELETE SET NULL,
  material TEXT NOT NULL DEFAULT '',
  family TEXT NOT NULL DEFAULT '',
  process_id INTEGER REFERENCES processes (id) ON DELETE SET NULL,
  process TEXT NOT NULL DEFAULT '',
  finishes TEXT NOT NULL DEFAULT '[]',
  x INTEGER, y INTEGER, z INTEGER,
  -- The same three from small to large, for looking up similar work.
  dim_s INTEGER, dim_m INTEGER, dim_l INTEGER,
  volume INTEGER, area INTEGER,
  unit TEXT NOT NULL DEFAULT 'mm' CHECK (unit IN ('mm', 'in')),
  drawing_unit TEXT NOT NULL DEFAULT 'mm' CHECK (drawing_unit IN ('mm', 'in')),
  drawing_unit_set INTEGER NOT NULL DEFAULT 0,
  quantities TEXT NOT NULL DEFAULT '[1,10,50]',
  yield_bp INTEGER NOT NULL DEFAULT 10000,
  currency TEXT NOT NULL,
  decimals INTEGER,
  -- {"<quantity>": e4}: unit prices the person wrote
  unit_prices TEXT NOT NULL DEFAULT '{}',
  note TEXT NOT NULL DEFAULT '',
  caution TEXT NOT NULL DEFAULT '',
  outcome TEXT NOT NULL DEFAULT 'unknown' CHECK (outcome IN ('unknown', 'won', 'lost')),
  confirmed_at INTEGER,
  -- What was confirmed: {quantities, make, material, inside, outside, total, unit_e4, price}
  confirmed TEXT,
  has_actual INTEGER NOT NULL DEFAULT 0,
  -- The past work the last draft came from.
  draft_from INTEGER REFERENCES parts (id) ON DELETE SET NULL,
  archived_at INTEGER,
  batch TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  changed_at INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  -- {"<field>": rev at which it was last changed}: reading a drawing moves `rev` while the person types.
  changes TEXT NOT NULL DEFAULT '{}'
) STRICT;
CREATE INDEX parts_open ON parts (archived_at, status, created_at);
CREATE INDEX parts_dims ON parts (dim_l, dim_m, dim_s);
CREATE INDEX parts_number ON parts (number, revision);
CREATE INDEX parts_batch ON parts (batch);

CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('pdf', 'png', 'jpg', 'webp', 'tiff')),
  size INTEGER NOT NULL,
  pages INTEGER NOT NULL,
  is_main INTEGER NOT NULL DEFAULT 0,
  -- Folder in the plugin's data folder that holds the original and the pictures of the pages.
  folder TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'unread' CHECK (state IN ('unread', 'reading', 'paused', 'read', 'failed')),
  way TEXT CHECK (way IN ('image', 'text', 'rules')),
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_part ON files (part_id);

CREATE TABLE pages (
  file_id INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  w INTEGER NOT NULL,
  h INTEGER NOT NULL,
  -- [{s, box: [x, y, w, h]}], the page being 1 wide and 1 high
  texts TEXT NOT NULL DEFAULT '[]',
  read INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (file_id, n)
) STRICT;

CREATE TABLE findings (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  file_id INTEGER REFERENCES files (id) ON DELETE CASCADE,
  page INTEGER,
  grp TEXT NOT NULL CHECK (grp IN ('setup', 'needs', 'features', 'dims', 'areas')),
  kind TEXT NOT NULL,
  text TEXT NOT NULL,
  value TEXT NOT NULL DEFAULT '{}',
  box TEXT,
  by TEXT NOT NULL CHECK (by IN ('ai', 'rules', 'person')),
  proof TEXT NOT NULL DEFAULT 'none' CHECK (proof IN ('match', 'check', 'image', 'none')),
  touched INTEGER NOT NULL DEFAULT 0,
  deleted INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX findings_part ON findings (part_id, deleted);

CREATE TABLE suggestions (
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  field TEXT NOT NULL CHECK (field IN ('number', 'revision', 'name', 'material', 'x', 'y', 'z')),
  value TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'accepted', 'rejected')),
  finding_id INTEGER REFERENCES findings (id) ON DELETE SET NULL,
  PRIMARY KEY (part_id, field)
) STRICT;

CREATE TABLE material_lines (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  name TEXT NOT NULL,
  method TEXT NOT NULL CHECK (method IN ('block', 'bar', 'sheet', 'direct')),
  -- base: values that were given (draft, list, first typing). own: {field: {v, at}} the person put in their place.
  base TEXT NOT NULL DEFAULT '{}',
  own TEXT NOT NULL DEFAULT '{}',
  amounts TEXT NOT NULL DEFAULT '{}',
  source TEXT NOT NULL DEFAULT '{}',
  note TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX material_lines_part ON material_lines (part_id, pos);

CREATE TABLE operations (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  name TEXT NOT NULL,
  place TEXT NOT NULL DEFAULT 'inside' CHECK (place IN ('inside', 'outside')),
  setup_unit TEXT NOT NULL DEFAULT 'm' CHECK (setup_unit IN ('h', 'm', 's')),
  run_unit TEXT NOT NULL DEFAULT 'm' CHECK (run_unit IN ('h', 'm', 's')),
  base TEXT NOT NULL DEFAULT '{}',
  own TEXT NOT NULL DEFAULT '{}',
  amounts TEXT NOT NULL DEFAULT '{}',
  source TEXT NOT NULL DEFAULT '{}',
  actual_setup_cs INTEGER,
  actual_run_cs INTEGER,
  note TEXT NOT NULL DEFAULT '',
  -- The review whose answer added this line.
  review_id INTEGER,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX operations_part ON operations (part_id, pos);

CREATE TABLE price_lines (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  name TEXT NOT NULL,
  scope TEXT NOT NULL CHECK (scope IN ('all', 'material', 'inside', 'outside')),
  mode TEXT NOT NULL CHECK (mode IN ('markup', 'margin')),
  -- The rate of every quantity, and {"<quantity>": bp} where the person wrote another one.
  bp INTEGER NOT NULL DEFAULT 0,
  own TEXT NOT NULL DEFAULT '{}',
  fixed INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX price_lines_part ON price_lines (part_id, pos);

CREATE TABLE rules (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  about TEXT NOT NULL DEFAULT '',
  cases TEXT NOT NULL,
  answers TEXT NOT NULL,
  assignee TEXT NOT NULL DEFAULT '',
  is_on INTEGER NOT NULL DEFAULT 1,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE reviews (
  id INTEGER PRIMARY KEY,
  part_id INTEGER NOT NULL REFERENCES parts (id) ON DELETE CASCADE,
  rule_id INTEGER REFERENCES rules (id) ON DELETE SET NULL,
  -- '' for a rule, else what the drawing leaves out: material, unit, tolerance, finish, thread, dims, or ai:<n>
  missing TEXT NOT NULL DEFAULT '',
  -- The finish it is about, when a rule asks for each finish by itself.
  subject TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL,
  about TEXT NOT NULL DEFAULT '',
  -- [{key, group, text, finding}]
  evidence TEXT NOT NULL DEFAULT '[]',
  answers TEXT NOT NULL DEFAULT '[]',
  assignee TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved', 'filled', 'gone')),
  answer TEXT,
  resolved_at INTEGER,
  fresh INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX reviews_part ON reviews (part_id, state);
CREATE INDEX reviews_rule ON reviews (rule_id, resolved_at);

CREATE TABLE searches (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  criteria TEXT NOT NULL
) STRICT;

-- The draft on the screen, one for each part, until it is used.
CREATE TABLE drafts (
  part_id INTEGER PRIMARY KEY REFERENCES parts (id) ON DELETE CASCADE,
  stamp TEXT NOT NULL,
  body TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;

-- The cost as it was before the last draft or copy.
CREATE TABLE cost_undo (
  part_id INTEGER PRIMARY KEY REFERENCES parts (id) ON DELETE CASCADE,
  body TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
