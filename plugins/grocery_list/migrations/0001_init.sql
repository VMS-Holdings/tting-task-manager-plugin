-- One row is one thing to buy, and once bought it is the record of that purchase.
CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  key TEXT NOT NULL,
  qty TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  mark TEXT NOT NULL DEFAULT '' CHECK (mark IN ('', 'must', 'maybe')),
  aisle TEXT NOT NULL,
  dish TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK (state IN ('to_buy', 'bought')),
  added_at INTEGER NOT NULL,
  bought_on TEXT,
  bought_at INTEGER,
  hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  CHECK ((state = 'bought') = (bought_on IS NOT NULL AND bought_at IS NOT NULL))
) STRICT;
CREATE INDEX items_state ON items (state, bought_at);
CREATE INDEX items_key ON items (key, state);

-- What is remembered about a thing, whether or not it is on the list. `aisle_by` is who chose the aisle.
CREATE TABLE things (
  key TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  aisle TEXT,
  aisle_by TEXT CHECK (aisle_by IN ('user', 'ai')),
  never INTEGER NOT NULL DEFAULT 0,
  rest_until TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- `name` is NULL while an aisle still has its first name, which follows the language of the app.
CREATE TABLE aisles (
  id TEXT PRIMARY KEY,
  name TEXT,
  pos INTEGER NOT NULL
) STRICT;
INSERT INTO aisles (id, pos) VALUES
  ('produce', 0), ('chilled', 1), ('meat', 2), ('dairy', 3), ('bakery', 4), ('grains', 5), ('pantry', 6),
  ('snacks', 7), ('drinks', 8), ('household', 9), ('care', 10), ('pet', 11), ('frozen', 12), ('other', 13);

-- What one change did, to take it back. Only the last ones are kept.
CREATE TABLE undo (
  batch TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
