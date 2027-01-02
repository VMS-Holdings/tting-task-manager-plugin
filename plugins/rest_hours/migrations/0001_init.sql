-- A day is 96 cells of 15 minutes. Spans are JSON [[from,to],...] in cells, in order, never touching. Dates are 'YYYY-MM-DD'.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE crew (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  dept TEXT NOT NULL CHECK (dept IN ('deck', 'engine', 'catering', 'other')),
  sample INTEGER NOT NULL DEFAULT 0,
  touched_at INTEGER,            -- when a person or an assistant last wrote this person's hours (ms)
  rev INTEGER NOT NULL DEFAULT 1
);

-- '#id' is a rank the plugin names in every language; anything else is what the person typed.
CREATE TABLE assignments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  crew_id INTEGER NOT NULL REFERENCES crew(id) ON DELETE CASCADE,
  rank TEXT NOT NULL,
  start_date TEXT NOT NULL,
  end_date TEXT CHECK (end_date IS NULL OR end_date >= start_date),
  watch INTEGER NOT NULL DEFAULT 0,
  may_vary INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  rev INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX assignments_crew ON assignments (crew_id, start_date);

-- In use from from_date until the next one of the same assignment. week: seven lists of spans, Monday first.
CREATE TABLE schedules (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  assignment_id INTEGER NOT NULL REFERENCES assignments(id) ON DELETE CASCADE,
  from_date TEXT NOT NULL,
  week TEXT NOT NULL,
  UNIQUE (assignment_id, from_date)
);

-- A day somebody wrote by hand. spans NULL: put back to the schedule. The row stays so that rev never goes back.
CREATE TABLE days (
  crew_id INTEGER NOT NULL REFERENCES crew(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  spans TEXT,
  rev INTEGER NOT NULL DEFAULT 1,
  edited_at INTEGER NOT NULL,
  PRIMARY KEY (crew_id, date)
) WITHOUT ROWID;

CREATE TABLE notes (
  crew_id INTEGER NOT NULL REFERENCES crew(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  text TEXT NOT NULL,
  PRIMARY KEY (crew_id, date)
) WITHOUT ROWID;

CREATE TABLE causes (
  crew_id INTEGER NOT NULL REFERENCES crew(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  activity TEXT,
  action TEXT,
  remark TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (crew_id, date)
) WITHOUT ROWID;

-- Limits are in cells. key: one of the four that come with the plugin.
CREATE TABLE rules (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  key TEXT UNIQUE,
  name TEXT NOT NULL DEFAULT '',
  about TEXT NOT NULL DEFAULT '',
  basis TEXT NOT NULL CHECK (basis IN ('rest', 'work')),
  cont INTEGER,
  per_day INTEGER,
  per_week INTEGER,
  split INTEGER,
  opa INTEGER NOT NULL DEFAULT 0,
  opa_day INTEGER NOT NULL DEFAULT 60,
  opa_three INTEGER NOT NULL DEFAULT 144,
  ex_day INTEGER NOT NULL DEFAULT 0,
  ex_week INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
);
INSERT INTO rules (id, key, basis, cont, per_day, per_week, split) VALUES
  (1, 'stcw', 'rest', 24, 40, 308, 40),
  (2, 'mlc_rest', 'rest', 24, 40, 308, 40),
  (3, 'mlc_work', 'work', 24, 56, 288, 40),
  (4, 'usc8104', 'work', NULL, 48, NULL, NULL);

-- rank '' is the whole ship. rule_id NULL: from this day the rank goes by the ship's rule again.
CREATE TABLE rule_use (
  rank TEXT NOT NULL,
  from_date TEXT NOT NULL,
  rule_id INTEGER REFERENCES rules(id),
  PRIMARY KEY (rank, from_date)
) WITHOUT ROWID;
INSERT INTO rule_use (rank, from_date, rule_id) VALUES ('', '0001-01-01', 1);

CREATE TABLE clocks (
  crew_id INTEGER PRIMARY KEY REFERENCES crew(id) ON DELETE CASCADE,
  started_at INTEGER NOT NULL,
  -- Set for work that has just ended: the quarter hour it ended in counts as work, the person rests already.
  ended_at INTEGER
);

-- What a batch changed, to take it back. before_spans NULL: the day was not written by hand.
CREATE TABLE changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  batch TEXT NOT NULL,
  crew_id INTEGER NOT NULL REFERENCES crew(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  before_spans TEXT,
  after_rev INTEGER NOT NULL,
  note TEXT,                     -- the note this batch wrote on a day that had none
  UNIQUE (batch, crew_id, date)
);
