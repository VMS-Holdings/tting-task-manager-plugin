CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- What was pasted. The notes made from it at one time share one row. `same` is the text with every run of white space as one space.
CREATE TABLE sources (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  text TEXT NOT NULL,
  same TEXT NOT NULL
) STRICT;

-- `people` and `tags` are JSON lists of names. `links` is a JSON list with one entry for each line of `body`: the lines of the source
-- it comes from, counted from 1.
CREATE TABLE notes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL CHECK (kind IN ('meeting', 'log', 'guide', 'memo')),
  date TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  people TEXT NOT NULL DEFAULT '[]',
  tags TEXT NOT NULL DEFAULT '[]',
  summary TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  links TEXT NOT NULL DEFAULT '[]',
  source_id INTEGER REFERENCES sources (id) ON DELETE SET NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  trashed_on TEXT CHECK (trashed_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
) STRICT;
CREATE INDEX notes_date ON notes (date);
CREATE INDEX notes_batch ON notes (batch);
CREATE INDEX notes_source ON notes (source_id);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  note_id INTEGER REFERENCES notes (id) ON DELETE CASCADE,
  text TEXT NOT NULL CHECK (text <> ''),
  status TEXT NOT NULL DEFAULT 'todo' CHECK (status IN ('todo', 'doing', 'done')),
  owner TEXT NOT NULL DEFAULT '',
  due TEXT CHECK (due GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX tasks_note ON tasks (note_id);
CREATE INDEX tasks_batch ON tasks (batch);
