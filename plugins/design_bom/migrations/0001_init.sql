CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
-- Highest number given out for each prefix (`100`, `eco`, `lot`). Never goes down while the person's own rows use it.
CREATE TABLE counters (key TEXT PRIMARY KEY, n INTEGER NOT NULL) STRICT;

-- Quantities and weights are whole numbers of 1/10000.
CREATE TABLE items (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, category TEXT NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL DEFAULT '',
  descr TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL DEFAULT 'ea', weight INTEGER, labels TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'design', rev TEXT NOT NULL DEFAULT '', photo TEXT,
  draws INTEGER REFERENCES items(id) ON DELETE SET NULL, draws_rev TEXT, file INTEGER,
  rel INTEGER, changed INTEGER NOT NULL DEFAULT 0, src_plugin TEXT, src_id TEXT,
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE UNIQUE INDEX items_ext ON items (lower(trim(ext))) WHERE trim(ext) <> '';

-- What was fixed when a change was approved. `snap` is the whole item then: its fields, BOM with the release of every child, drawings with their file.
CREATE TABLE releases (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, rev TEXT NOT NULL, status TEXT NOT NULL,
  change INTEGER, at INTEGER NOT NULL, day TEXT NOT NULL, snap TEXT NOT NULL,
  starts TEXT, ends TEXT, lot INTEGER, replaced INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX releases_item ON releases (item, id);

CREATE TABLE bom (
  id INTEGER PRIMARY KEY, parent INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, child INTEGER NOT NULL REFERENCES items(id),
  qty INTEGER NOT NULL, seq TEXT NOT NULL DEFAULT '', refs TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
  pin INTEGER REFERENCES releases(id), pos INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX bom_parent ON bom (parent, pos);
CREATE INDEX bom_child ON bom (child);

CREATE TABLE links (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, doc INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  pin INTEGER REFERENCES releases(id), pos INTEGER NOT NULL DEFAULT 0, UNIQUE (item, doc)
) STRICT;
-- The content is in `files/<sha>` of the data folder, once for each content.
CREATE TABLE files (
  id INTEGER PRIMARY KEY, doc INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, n INTEGER NOT NULL, name TEXT NOT NULL,
  size INTEGER NOT NULL, sha TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, by TEXT NOT NULL, UNIQUE (doc, n)
) STRICT;

CREATE TABLE history (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, at INTEGER NOT NULL, by TEXT NOT NULL, kind TEXT NOT NULL,
  change INTEGER, rel INTEGER, rev TEXT NOT NULL, status TEXT NOT NULL, changed INTEGER NOT NULL DEFAULT 0, memo TEXT NOT NULL DEFAULT '',
  diffs TEXT NOT NULL DEFAULT '[]', snap TEXT NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX history_item ON history (item, id);
-- What a change, lot, supplier or delivery said at each `v`, as pairs of field and text: what to show when two hands edit the same one.
CREATE TABLE edits (
  tab TEXT NOT NULL, id INTEGER NOT NULL, v INTEGER NOT NULL, by TEXT NOT NULL, said TEXT NOT NULL, PRIMARY KEY (tab, id, v)
) STRICT;

CREATE TABLE changes (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', descr TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft', result TEXT NOT NULL DEFAULT 'none', mode TEXT NOT NULL DEFAULT 'first',
  by_date INTEGER NOT NULL DEFAULT 0, starts TEXT, ends TEXT, by_lot INTEGER NOT NULL DEFAULT 0, lot INTEGER, override INTEGER NOT NULL DEFAULT 0,
  checks TEXT, checked INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, closed INTEGER, v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE TABLE change_lines (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  auto INTEGER NOT NULL DEFAULT 0, next_status TEXT NOT NULL, next_rev TEXT NOT NULL DEFAULT '', own_rev INTEGER NOT NULL DEFAULT 0,
  was_rev TEXT, was_status TEXT, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (change, item)
) STRICT;
CREATE INDEX change_lines_item ON change_lines (item);
CREATE TABLE approvers (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, name TEXT NOT NULL, me INTEGER NOT NULL DEFAULT 0,
  decision TEXT, memo TEXT NOT NULL DEFAULT '', at INTEGER, proxy INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (change, name)
) STRICT;
CREATE TABLE change_files (id INTEGER PRIMARY KEY, change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, name TEXT NOT NULL, size INTEGER NOT NULL, sha TEXT NOT NULL) STRICT;
-- Everything that happened, for the log of a change and for what is new on the first screen.
CREATE TABLE log (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, by TEXT NOT NULL, what TEXT NOT NULL, change INTEGER REFERENCES changes(id) ON DELETE CASCADE,
  item INTEGER REFERENCES items(id) ON DELETE CASCADE, lot INTEGER, delivery INTEGER, name TEXT NOT NULL DEFAULT '', number TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX log_change ON log (change);

CREATE TABLE lots (
  id INTEGER PRIMARY KEY, n INTEGER NOT NULL UNIQUE, item INTEGER NOT NULL REFERENCES items(id), rel INTEGER NOT NULL REFERENCES releases(id),
  qty INTEGER NOT NULL, due TEXT NOT NULL, labels TEXT NOT NULL DEFAULT '[]', note TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT 'wait',
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
-- `per` as exact text: a product of quantities can have more than four decimals.
CREATE TABLE lot_rows (
  lot INTEGER NOT NULL REFERENCES lots(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id), rel INTEGER NOT NULL REFERENCES releases(id),
  per TEXT NOT NULL, qty TEXT NOT NULL, manual INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (lot, item, rel)
) STRICT;
CREATE INDEX lots_item ON lots (item);
CREATE INDEX lot_rows_item ON lot_rows (item);

CREATE TABLE suppliers (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, person TEXT NOT NULL DEFAULT '', mail TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '', ended INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE TABLE change_suppliers (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, supplier INTEGER NOT NULL REFERENCES suppliers(id) ON DELETE CASCADE, PRIMARY KEY (change, supplier)
) STRICT;
CREATE TABLE deliveries (
  id INTEGER PRIMARY KEY, supplier INTEGER NOT NULL REFERENCES suppliers(id), change INTEGER REFERENCES changes(id) ON DELETE SET NULL,
  message TEXT NOT NULL DEFAULT '', reply_due TEXT, sample INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE TABLE delivery_lines (
  id INTEGER PRIMARY KEY, delivery INTEGER NOT NULL REFERENCES deliveries(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id),
  rel INTEGER NOT NULL REFERENCES releases(id), UNIQUE (delivery, item)
) STRICT;
CREATE INDEX delivery_lines_item ON delivery_lines (item);
CREATE INDEX links_doc ON links (doc);
CREATE TABLE sends (id INTEGER PRIMARY KEY, delivery INTEGER NOT NULL REFERENCES deliveries(id) ON DELETE CASCADE, day TEXT NOT NULL, how TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
CREATE INDEX sends_delivery ON sends (delivery);
-- What suppliers answered, as the person wrote it down. A row taken back keeps its place with `undone`.
CREATE TABLE acks (
  id INTEGER PRIMARY KEY, line INTEGER NOT NULL REFERENCES delivery_lines(id) ON DELETE CASCADE, kind TEXT NOT NULL, day TEXT NOT NULL, time TEXT,
  person TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, undone INTEGER
) STRICT;
CREATE INDEX acks_line ON acks (line);
CREATE TABLE stopped (supplier INTEGER NOT NULL REFERENCES suppliers(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, PRIMARY KEY (supplier, item)) STRICT;
CREATE TABLE notified (key TEXT PRIMARY KEY) STRICT;
