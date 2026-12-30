-- AUTOINCREMENT: an open form still holds the numbers of what was removed, so a number is never given twice.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE classes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;

CREATE TABLE students (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  class_id INTEGER NOT NULL REFERENCES classes (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  -- 1: came with the sample. In a sample class, 0 is what the person added.
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  UNIQUE (class_id, name)
) STRICT;

-- No row: nothing was recorded that day. Late and make-up are tags of a day the student came.
CREATE TABLE marks (
  student_id INTEGER NOT NULL REFERENCES students (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('present', 'early', 'absent')),
  tag TEXT NOT NULL DEFAULT '' CHECK (tag IN ('', 'late', 'makeup') AND (tag = '' OR state = 'present')),
  PRIMARY KEY (student_id, day)
) STRICT, WITHOUT ROWID;
CREATE INDEX marks_day ON marks (day);

CREATE TABLE exams (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  class_id INTEGER NOT NULL REFERENCES classes (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('achievement', 'monthly', 'weekly', 'quiz', 'other')),
  name TEXT NOT NULL,
  -- 0: comments only, no score
  graded INTEGER NOT NULL DEFAULT 1,
  unit TEXT NOT NULL DEFAULT 'point' CHECK (unit IN ('point', 'count')),
  full INTEGER NOT NULL DEFAULT 100 CHECK (full BETWEEN 1 AND 9999),
  items INTEGER CHECK (items BETWEEN 1 AND 999),
  scope TEXT NOT NULL DEFAULT '[]',
  note TEXT NOT NULL DEFAULT '',
  -- 1: for the school only, never in a report
  hidden INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX exams_class_day ON exams (class_id, day);

-- `tenths`: the score times ten. A student who did not take the exam has no row.
CREATE TABLE scores (
  exam_id INTEGER NOT NULL REFERENCES exams (id) ON DELETE CASCADE,
  student_id INTEGER NOT NULL REFERENCES students (id) ON DELETE CASCADE,
  tenths INTEGER CHECK (tenths >= 0),
  comment TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (exam_id, student_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX scores_student ON scores (student_id);

CREATE TABLE reports (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  class_id INTEGER NOT NULL REFERENCES classes (id) ON DELETE CASCADE,
  -- the name of the class when the report was finished
  class_name TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL,
  start TEXT NOT NULL,
  end TEXT NOT NULL,
  with_marks INTEGER NOT NULL DEFAULT 0,
  with_scores INTEGER NOT NULL DEFAULT 0,
  with_average INTEGER NOT NULL DEFAULT 1,
  opinion TEXT NOT NULL DEFAULT '',
  writer TEXT NOT NULL DEFAULT '',
  -- milliseconds. NULL: still a draft
  done_at INTEGER,
  -- the numbers of the period when the report was finished
  material TEXT,
  created_at INTEGER NOT NULL,
  saved_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX reports_class ON reports (class_id);

CREATE TABLE report_exams (
  report_id INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  exam_id INTEGER NOT NULL REFERENCES exams (id) ON DELETE CASCADE,
  PRIMARY KEY (report_id, exam_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE report_students (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  report_id INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  -- NULL: the student was removed after the report was finished
  student_id INTEGER REFERENCES students (id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  included INTEGER NOT NULL DEFAULT 1,
  phrase INTEGER NOT NULL DEFAULT 1 CHECK (phrase BETWEEN 1 AND 10),
  touched INTEGER NOT NULL DEFAULT 0,
  opinion TEXT NOT NULL DEFAULT '',
  -- a draft nobody has read yet: 'ai', or 'numbers' when the model did not answer
  draft TEXT NOT NULL DEFAULT '' CHECK (draft IN ('', 'ai', 'numbers')),
  -- 1: the draft has a number that is not in the records
  doubt INTEGER NOT NULL DEFAULT 0,
  -- [{ id, name, size }] of `files`
  files TEXT NOT NULL DEFAULT '[]',
  -- what the finished report shows, as it was when it was finished
  paper TEXT,
  UNIQUE (report_id, student_id)
) STRICT;

-- Copies kept in `<data>/files/<id>/`.
CREATE TABLE files (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  at INTEGER NOT NULL
) STRICT;

-- `undo`: what the import made and what stood there before.
CREATE TABLE imports (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('attendance', 'scores')),
  at INTEGER NOT NULL,
  counts TEXT NOT NULL,
  undo TEXT NOT NULL
) STRICT;
