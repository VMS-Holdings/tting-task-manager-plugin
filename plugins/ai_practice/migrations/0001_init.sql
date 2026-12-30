CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- A course is `c01`…`c12` (texts in locales/) or `m<id>` (a row of `made`). Times are UTC milliseconds.
CREATE TABLE enrolled (
  course TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  fav INTEGER NOT NULL DEFAULT 0,
  seq INTEGER NOT NULL DEFAULT 0,
  last_unit TEXT,
  left_at INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE units (
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  status TEXT NOT NULL,
  done_at INTEGER,
  score REAL,
  picked TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (course, unit)
) STRICT;

CREATE TABLE task_time (
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  limit_min INTEGER,
  due TEXT,
  due_time TEXT,
  ends TEXT NOT NULL DEFAULT 'graded',
  started_at INTEGER,
  closed_at INTEGER,
  PRIMARY KEY (course, unit)
) STRICT;

CREATE TABLE drafts (
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  text TEXT NOT NULL,
  rev INTEGER NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (course, unit)
) STRICT;

CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  size INTEGER NOT NULL,
  text TEXT,
  at INTEGER NOT NULL
) STRICT;

CREATE TABLE subs (
  id INTEGER PRIMARY KEY,
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  kind TEXT NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  file INTEGER,
  session INTEGER,
  at INTEGER NOT NULL,
  state TEXT NOT NULL,
  goals TEXT,
  score INTEGER,
  comment TEXT NOT NULL DEFAULT '',
  pass INTEGER,
  by_who TEXT,
  auto INTEGER NOT NULL DEFAULT 0,
  ends TEXT NOT NULL DEFAULT 'graded',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX subs_unit ON subs (course, unit, id);

CREATE TABLE tests (
  id INTEGER PRIMARY KEY,
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  questions TEXT NOT NULL,
  answers TEXT NOT NULL DEFAULT '[]',
  at INTEGER NOT NULL,
  done_at INTEGER,
  score REAL,
  pass INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX tests_unit ON tests (course, unit, id);

-- kind: try (inside a task), role, drill, story
CREATE TABLE sessions (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  state TEXT NOT NULL,
  topic TEXT NOT NULL DEFAULT '',
  -- The job or interest the topic was found for.
  person TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  intro TEXT NOT NULL DEFAULT '',
  scene TEXT NOT NULL DEFAULT '',
  goals TEXT NOT NULL DEFAULT '[]',
  me TEXT NOT NULL DEFAULT '',
  ai TEXT NOT NULL DEFAULT '',
  prompt TEXT NOT NULL DEFAULT '',
  opening TEXT NOT NULL DEFAULT '',
  first TEXT NOT NULL DEFAULT 'ai',
  course TEXT,
  unit TEXT,
  secs INTEGER NOT NULL DEFAULT 0,
  quiet_until INTEGER NOT NULL DEFAULT 0,
  score INTEGER,
  result TEXT,
  by_who TEXT,
  mastery REAL NOT NULL DEFAULT 20,
  hits INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 0,
  streak INTEGER NOT NULL DEFAULT 0,
  waiting INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  done_at INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE messages (
  id INTEGER PRIMARY KEY,
  session INTEGER NOT NULL REFERENCES sessions (id),
  who TEXT NOT NULL,
  text TEXT NOT NULL,
  failed INTEGER NOT NULL DEFAULT 0,
  off INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX messages_session ON messages (session, id);

-- `shown` is 0 while the question waits behind the one on the screen. `waiting` of a session: the person wants the next one now.
CREATE TABLE questions (
  id INTEGER PRIMARY KEY,
  session INTEGER NOT NULL REFERENCES sessions (id),
  ask TEXT NOT NULL,
  options TEXT NOT NULL,
  answer INTEGER NOT NULL,
  level TEXT NOT NULL,
  ready TEXT,
  picked INTEGER,
  mastery REAL,
  shown INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX questions_session ON questions (session, id);

CREATE TABLE scenes (
  id INTEGER PRIMARY KEY,
  session INTEGER NOT NULL REFERENCES sessions (id),
  text TEXT NOT NULL,
  art TEXT NOT NULL,
  options TEXT NOT NULL,
  picked INTEGER,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX scenes_session ON scenes (session, id);

CREATE TABLE made (
  id INTEGER PRIMARY KEY,
  topic TEXT NOT NULL,
  person TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  about TEXT NOT NULL DEFAULT '',
  way TEXT NOT NULL,
  prefs TEXT NOT NULL DEFAULT '{}',
  file INTEGER,
  lang TEXT NOT NULL,
  at INTEGER NOT NULL,
  quiz TEXT,
  picks TEXT NOT NULL DEFAULT '[]',
  task TEXT,
  told INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE chapters (
  made INTEGER NOT NULL REFERENCES made (id),
  n INTEGER NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  covers TEXT NOT NULL DEFAULT '',
  text TEXT,
  art TEXT NOT NULL DEFAULT 'made',
  read_at INTEGER,
  PRIMARY KEY (made, n)
) STRICT;

CREATE TABLE helper (
  course TEXT NOT NULL,
  unit TEXT NOT NULL,
  msgs TEXT NOT NULL,
  back TEXT,
  at INTEGER NOT NULL,
  PRIMARY KEY (course, unit)
) STRICT;

-- Work of the AI that goes on behind the screen, one row per thing it works on: run, failed or cut (the app closed). An answer
-- counts only while its `turn` is still the one here.
CREATE TABLE jobs (
  key TEXT PRIMARY KEY,
  what TEXT NOT NULL,
  state TEXT NOT NULL,
  turn INTEGER NOT NULL,
  slow INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
