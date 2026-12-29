-- Every moment is this computer's local time as text, YYYY-MM-DDTHH:MM:SS.mmm. Days are YYYY-MM-DD and times HH:MM.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- The posting some cards were read from.
CREATE TABLE sources (
  id INTEGER PRIMARY KEY,
  text TEXT NOT NULL
) STRICT;

CREATE TABLE cards (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  company TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT '',
  employment TEXT,
  stage TEXT NOT NULL DEFAULT 'writing',
  stage_at TEXT NOT NULL,
  deadline_kind TEXT NOT NULL DEFAULT 'unknown',
  deadline_date TEXT,
  deadline_time TEXT,
  memo TEXT NOT NULL DEFAULT '',
  wants TEXT NOT NULL DEFAULT '[]',
  source_id INTEGER REFERENCES sources (id),
  trashed_at TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  -- Which row of the sample this is, so that it is not added twice.
  sample_key TEXT,
  batch TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE questions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  card_id INTEGER NOT NULL REFERENCES cards (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  text TEXT NOT NULL,
  most INTEGER,
  unit TEXT NOT NULL DEFAULT 'chars',
  spaces INTEGER NOT NULL DEFAULT 1,
  answer TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1,
  updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX questions_card ON questions (card_id, pos);

CREATE TABLE history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  question_id INTEGER NOT NULL REFERENCES questions (id) ON DELETE CASCADE,
  at TEXT NOT NULL,
  why TEXT NOT NULL,
  answer TEXT NOT NULL
) STRICT;
CREATE INDEX history_question ON history (question_id, id);

CREATE TABLE drafts (
  question_id INTEGER PRIMARY KEY REFERENCES questions (id) ON DELETE CASCADE,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  card_id INTEGER NOT NULL REFERENCES cards (id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'other',
  date TEXT NOT NULL,
  time TEXT,
  note TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX events_card ON events (card_id, date);

CREATE TABLE experiences (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  period TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL,
  tags TEXT NOT NULL DEFAULT '[]',
  sample INTEGER NOT NULL DEFAULT 0,
  sample_key TEXT,
  rev INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
