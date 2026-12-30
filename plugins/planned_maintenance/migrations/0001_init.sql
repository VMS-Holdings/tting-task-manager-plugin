-- Days are 'YYYY-MM-DD' of this computer, moments are unix milliseconds, `sample` marks made-up rows, `rev` counts edits of a row.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE depts (id INTEGER PRIMARY KEY, key TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', ord INTEGER NOT NULL DEFAULT 0);
-- An empty name is read from the words of the language: `rank.<key>`, `dept.<key>`.
CREATE TABLE ranks (id INTEGER PRIMARY KEY, key TEXT NOT NULL DEFAULT '', abbr TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', dept INTEGER REFERENCES depts(id), ord INTEGER NOT NULL DEFAULT 0);

CREATE TABLE vessels (
  id INTEGER PRIMARY KEY, no INTEGER NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'other', team TEXT NOT NULL DEFAULT '',
  photo TEXT, budget REAL, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1);

-- vessel IS NULL: the tree every vessel shares.
CREATE TABLE components (
  id INTEGER PRIMARY KEY, vessel INTEGER REFERENCES vessels(id) ON DELETE CASCADE, parent INTEGER REFERENCES components(id) ON DELETE CASCADE,
  name TEXT NOT NULL, ord INTEGER NOT NULL DEFAULT 0, fleet_id INTEGER REFERENCES components(id) ON DELETE SET NULL,
  critical INTEGER NOT NULL DEFAULT 0, class INTEGER NOT NULL DEFAULT 0, class_code TEXT NOT NULL DEFAULT '',
  location TEXT NOT NULL DEFAULT '', maker TEXT NOT NULL DEFAULT '', serial TEXT NOT NULL DEFAULT '', counter INTEGER NOT NULL DEFAULT 0,
  batch TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1);
CREATE INDEX components_vessel ON components(vessel);
CREATE INDEX components_parent ON components(parent);

-- The state of a part is its latest row by day, then by id.
CREATE TABLE conditions (id INTEGER PRIMARY KEY, component INTEGER NOT NULL REFERENCES components(id) ON DELETE CASCADE, day TEXT NOT NULL,
  condition TEXT NOT NULL, completion INTEGER, at INTEGER NOT NULL);
CREATE INDEX conditions_component ON conditions(component, day);

-- What is done and how often. component is a part of one vessel or of the shared tree. checklist, parts and intervals are JSON lists.
CREATE TABLE definitions (
  id INTEGER PRIMARY KEY, component INTEGER NOT NULL REFERENCES components(id) ON DELETE CASCADE, name TEXT NOT NULL,
  rank INTEGER REFERENCES ranks(id), by TEXT NOT NULL DEFAULT 'crew', timing TEXT NOT NULL DEFAULT 'any', start_on TEXT,
  warn_n REAL NOT NULL DEFAULT 7, warn_unit TEXT NOT NULL DEFAULT 'day', code TEXT NOT NULL DEFAULT '', staff INTEGER, minutes INTEGER NOT NULL DEFAULT 0,
  cost REAL, description TEXT NOT NULL DEFAULT '', checklist TEXT NOT NULL DEFAULT '[]', parts TEXT NOT NULL DEFAULT '[]', intervals TEXT NOT NULL DEFAULT '[]',
  critical INTEGER NOT NULL DEFAULT 0, class INTEGER NOT NULL DEFAULT 0, safety INTEGER NOT NULL DEFAULT 0, env INTEGER NOT NULL DEFAULT 0, approval INTEGER NOT NULL DEFAULT 0,
  batch TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1);
CREATE INDEX definitions_component ON definitions(component);

-- A definition on one part of a vessel. The due day is never saved. base_* is the last finished cycle, moved_* the move of this cycle.
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY, definition INTEGER NOT NULL REFERENCES definitions(id) ON DELETE CASCADE, component INTEGER NOT NULL REFERENCES components(id) ON DELETE CASCADE,
  start_on TEXT, base_on TEXT, base_hours REAL, base_due TEXT, created_on TEXT NOT NULL, created_hours REAL,
  moved_on TEXT, moved_hours REAL, moves INTEGER NOT NULL DEFAULT 0,
  vendor TEXT NOT NULL DEFAULT '', visit_on TEXT, visit_days INTEGER, visit_ok INTEGER NOT NULL DEFAULT 0,
  batch TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1, UNIQUE (definition, component));
CREATE INDEX jobs_component ON jobs(component);

CREATE TABLE moves (
  id INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE, from_on TEXT, to_on TEXT, from_hours REAL, to_hours REAL,
  reason TEXT NOT NULL, state TEXT NOT NULL, by TEXT NOT NULL, at INTEGER NOT NULL, decided_by TEXT, decided_at INTEGER, before TEXT);
CREATE INDEX moves_job ON moves(job);

-- Outlives the job, the definition and the part, so it keeps their names. `before` is what undoing puts back.
CREATE TABLE completions (
  id INTEGER PRIMARY KEY, job INTEGER REFERENCES jobs(id) ON DELETE SET NULL, component INTEGER REFERENCES components(id) ON DELETE SET NULL,
  vessel INTEGER NOT NULL REFERENCES vessels(id) ON DELETE CASCADE, name TEXT NOT NULL, component_name TEXT NOT NULL, path TEXT NOT NULL DEFAULT '[]', rank INTEGER,
  critical INTEGER NOT NULL DEFAULT 0, class INTEGER NOT NULL DEFAULT 0, minutes INTEGER NOT NULL DEFAULT 0,
  done_on TEXT NOT NULL, done_hours REAL, due_on TEXT, due_hours REAL, memo TEXT NOT NULL DEFAULT '', condition TEXT NOT NULL DEFAULT '',
  checks TEXT NOT NULL DEFAULT '[]', by TEXT NOT NULL DEFAULT '', cost REAL, approval TEXT NOT NULL DEFAULT 'none', back_reason TEXT NOT NULL DEFAULT '',
  decided_by TEXT, decided_at INTEGER, late_entry INTEGER NOT NULL DEFAULT 0, reading INTEGER, before TEXT, at INTEGER NOT NULL,
  batch TEXT, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1);
CREATE INDEX completions_vessel ON completions(vessel, done_on);
CREATE INDEX completions_job ON completions(job, done_on);

CREATE TABLE readings (id INTEGER PRIMARY KEY, component INTEGER NOT NULL REFERENCES components(id) ON DELETE CASCADE, day TEXT NOT NULL, hours REAL NOT NULL,
  by TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, batch TEXT, UNIQUE (component, day));

CREATE TABLE stays (id INTEGER PRIMARY KEY, vessel INTEGER NOT NULL REFERENCES vessels(id) ON DELETE CASCADE, kind TEXT NOT NULL, place TEXT NOT NULL DEFAULT '',
  start_on TEXT NOT NULL, end_on TEXT NOT NULL);

CREATE TABLE comments (id INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE, by TEXT NOT NULL, at INTEGER NOT NULL, text TEXT NOT NULL);

-- owner: definition, component or completion. path is below the data folder.
CREATE TABLE files (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, owner_id INTEGER NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL, path TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX files_owner ON files(owner, owner_id);

-- Only ever added to. was and now are JSON values.
CREATE TABLE changes (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, by TEXT NOT NULL, ai INTEGER NOT NULL DEFAULT 0, target TEXT NOT NULL, target_id INTEGER,
  vessel INTEGER, component INTEGER, name TEXT NOT NULL, field TEXT NOT NULL, was TEXT, now TEXT, sample INTEGER NOT NULL DEFAULT 0);
CREATE INDEX changes_at ON changes(at);

CREATE TABLE daily (day TEXT NOT NULL, vessel INTEGER NOT NULL REFERENCES vessels(id) ON DELETE CASCADE, moved INTEGER NOT NULL, overdue INTEGER NOT NULL, critical INTEGER NOT NULL,
  PRIMARY KEY (day, vessel)) WITHOUT ROWID;
