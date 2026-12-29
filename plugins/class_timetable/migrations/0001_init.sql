CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- Days are YYYY-MM-DD and times are minutes after midnight, both as this computer's clock shows them.
CREATE TABLE semesters (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  first_day TEXT NOT NULL,
  last_day TEXT NOT NULL,
  period_start INTEGER NOT NULL DEFAULT 540,
  period_minutes INTEGER NOT NULL DEFAULT 60,
  study_from INTEGER NOT NULL DEFAULT 540,
  study_to INTEGER NOT NULL DEFAULT 1320,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE courses (
  id INTEGER PRIMARY KEY,
  semester INTEGER NOT NULL REFERENCES semesters (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  -- The name without spaces, in lower case.
  same TEXT NOT NULL,
  teacher TEXT NOT NULL DEFAULT '',
  credits REAL,
  color TEXT NOT NULL,
  grading TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  UNIQUE (semester, same)
) STRICT;

-- `day` is 1 for Monday to 7 for Sunday.
CREATE TABLE times (
  id INTEGER PRIMARY KEY,
  course INTEGER NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
  day INTEGER NOT NULL,
  from_min INTEGER NOT NULL,
  to_min INTEGER NOT NULL,
  room TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX times_course ON times (course);

-- `kind` is task, exam or prep. A task has its deadline in `from_min`, and an empty `date` when it has no deadline.
CREATE TABLE items (
  id INTEGER PRIMARY KEY,
  semester INTEGER NOT NULL REFERENCES semesters (id) ON DELETE CASCADE,
  course INTEGER REFERENCES courses (id) ON DELETE CASCADE,
  prep_of INTEGER REFERENCES items (id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  date TEXT NOT NULL,
  from_min INTEGER,
  to_min INTEGER,
  place TEXT NOT NULL DEFAULT '',
  scope TEXT NOT NULL DEFAULT '',
  weight REAL,
  memo TEXT NOT NULL DEFAULT '',
  done_at INTEGER
) STRICT;
CREATE INDEX items_semester ON items (semester, date);
CREATE INDEX items_course ON items (course);
CREATE INDEX items_prep_of ON items (prep_of);

-- `state` is reading, ready, applied, discarded or failed. `run` tells one reading from the next, so a stopped one changes nothing.
CREATE TABLE drafts (
  id INTEGER PRIMARY KEY,
  semester INTEGER NOT NULL REFERENCES semesters (id) ON DELETE CASCADE,
  text TEXT NOT NULL,
  cut INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL,
  run TEXT NOT NULL DEFAULT '',
  error TEXT,
  -- What was read, as the person has corrected it.
  data TEXT,
  -- What applying it made and changed, with the values before, to undo it.
  applied TEXT,
  created_at INTEGER NOT NULL,
  applied_at INTEGER
) STRICT;
CREATE INDEX drafts_semester ON drafts (semester);
