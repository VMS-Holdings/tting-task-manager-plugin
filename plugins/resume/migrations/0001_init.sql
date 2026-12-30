CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- `doc` is the whole resume as JSON (src/doc.rs). `name` and `edited` are copies for the list.
CREATE TABLE resumes (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  made INTEGER NOT NULL,
  edited INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  doc TEXT NOT NULL
) STRICT;

-- One save is one row: `side` is 'undo' or 'redo', the highest `n` is taken first. `doc` is what that step goes back to.
CREATE TABLE steps (
  resume INTEGER NOT NULL REFERENCES resumes (id) ON DELETE CASCADE,
  side TEXT NOT NULL,
  n INTEGER NOT NULL,
  part TEXT NOT NULL,
  grp TEXT NOT NULL DEFAULT '',
  doc TEXT NOT NULL,
  PRIMARY KEY (resume, side, n)
) STRICT;

CREATE TABLE versions (
  id INTEGER PRIMARY KEY,
  resume INTEGER NOT NULL REFERENCES resumes (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  why TEXT NOT NULL,
  doc TEXT NOT NULL
) STRICT;
CREATE INDEX versions_of ON versions (resume, at);

-- What was typed and not saved. `base` is the rev the form was opened with.
CREATE TABLE drafts (
  resume INTEGER NOT NULL REFERENCES resumes (id) ON DELETE CASCADE,
  part TEXT NOT NULL,
  base INTEGER NOT NULL,
  body TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (resume, part)
) STRICT;

CREATE TABLE photos (
  resume INTEGER PRIMARY KEY REFERENCES resumes (id) ON DELETE CASCADE,
  jpg BLOB NOT NULL
) STRICT;
