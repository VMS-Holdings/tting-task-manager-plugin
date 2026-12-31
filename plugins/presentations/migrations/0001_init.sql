CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- What a deck is made from: the words, the choices, and how far it got.
CREATE TABLE drafts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  data TEXT NOT NULL,
  step TEXT NOT NULL CHECK (step IN ('input', 'outline', 'making', 'done')),
  deck_id INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL,
  edited INTEGER NOT NULL,
  removed INTEGER
) STRICT;
CREATE INDEX drafts_recent ON drafts (removed, edited DESC);

CREATE TABLE outline_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  draft_id INTEGER NOT NULL REFERENCES drafts (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  text TEXT NOT NULL,
  layout TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX outline_items_draft ON outline_items (draft_id, pos);

CREATE TABLE decks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  data TEXT NOT NULL,
  starred INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  draft_id INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  slides INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL,
  edited INTEGER NOT NULL,
  trashed INTEGER
) STRICT;
CREATE INDEX decks_edited ON decks (trashed, edited DESC);
CREATE INDEX decks_created ON decks (trashed, created DESC);
CREATE INDEX decks_title ON decks (trashed, title COLLATE NOCASE);

CREATE TABLE slides (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  deck_id INTEGER NOT NULL REFERENCES decks (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  data TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX slides_deck ON slides (deck_id, pos);

-- `file` is a name in the plugin's `pictures` folder. A drawing of the model is kept in `svg`, with the names of the colors in it.
CREATE TABLE pictures (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  source TEXT NOT NULL CHECK (source IN ('own', 'ai', 'found', 'sample')),
  file TEXT NOT NULL DEFAULT '',
  svg TEXT NOT NULL DEFAULT '',
  w INTEGER NOT NULL,
  h INTEGER NOT NULL,
  alt TEXT NOT NULL DEFAULT '',
  author TEXT NOT NULL DEFAULT '',
  license TEXT NOT NULL DEFAULT '',
  page TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL
) STRICT;

CREATE TABLE suggestions (
  deck_id INTEGER PRIMARY KEY REFERENCES decks (id) ON DELETE CASCADE,
  asked TEXT NOT NULL,
  data TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;

CREATE TABLE versions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  deck_id INTEGER NOT NULL REFERENCES decks (id) ON DELETE CASCADE,
  why TEXT NOT NULL,
  data TEXT NOT NULL,
  slides INTEGER NOT NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX versions_deck ON versions (deck_id, at DESC);

-- One line for each change, for undo. `owner` is 'deck:<id>' or 'draft:<id>'.
CREATE TABLE changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  owner TEXT NOT NULL,
  what TEXT NOT NULL,
  field TEXT NOT NULL DEFAULT '',
  data TEXT NOT NULL,
  undone INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX changes_owner ON changes (owner, id DESC);
