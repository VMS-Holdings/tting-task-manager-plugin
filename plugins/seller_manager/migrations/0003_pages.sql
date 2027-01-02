-- A detail page: its sections, their words and pictures, as one JSON document.
CREATE TABLE pages (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL CHECK (kind IN ('page', 'words')),
  product_id INTEGER REFERENCES products (id) ON DELETE SET NULL,
  body TEXT NOT NULL DEFAULT '{}',
  made_at INTEGER NOT NULL,
  changed_at INTEGER NOT NULL
);
