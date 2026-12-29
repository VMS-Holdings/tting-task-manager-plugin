-- What the person wrote: jobs, 3.3% income, family, spending, to-dos. `body` is the JSON of `model.rs`.
CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('job', 'side', 'family', 'spend', 'todo')),
  body TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX records_kind ON records (kind, id);

-- One of each: me, note, draft, finds, dismissed, hide, rev, lang, config.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- What was there before a change, so that change alone can be taken back.
CREATE TABLE undo (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  token TEXT NOT NULL UNIQUE,
  body TEXT NOT NULL
) STRICT;
