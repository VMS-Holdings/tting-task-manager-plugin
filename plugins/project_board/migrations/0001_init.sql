-- Days are `YYYY-MM-DD` of this computer.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE projects (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  goal TEXT NOT NULL DEFAULT '',
  start TEXT NOT NULL,
  due TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  -- Counts every change of its tasks, people, labels, stages and days.
  rev INTEGER NOT NULL DEFAULT 0,
  -- The last suggestion of the AI, as JSON with the `rev` and the day it was made for.
  offer TEXT
) STRICT;

CREATE TABLE people (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT '',
  pos INTEGER NOT NULL
) STRICT;
CREATE INDEX people_project ON people (project);

CREATE TABLE labels (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  color INTEGER NOT NULL,
  pos INTEGER NOT NULL
) STRICT;
CREATE INDEX labels_project ON labels (project);

-- The first stage is "not started", the last one "done".
CREATE TABLE stages (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  pos INTEGER NOT NULL,
  folded INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX stages_project ON stages (project);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  -- Empty only for an archived task whose stage was removed.
  stage INTEGER REFERENCES stages (id) ON DELETE SET NULL,
  pos INTEGER NOT NULL,
  title TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  start TEXT,
  due TEXT,
  person INTEGER REFERENCES people (id) ON DELETE SET NULL,
  label INTEGER REFERENCES labels (id) ON DELETE SET NULL,
  blocked TEXT NOT NULL DEFAULT '',
  done_on TEXT,
  archived_on TEXT,
  -- In the sample: 1 when the person added or changed it.
  touched INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX tasks_project ON tasks (project);

-- `task` waits for `before`.
CREATE TABLE links (
  task INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  before INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  PRIMARY KEY (task, before)
) STRICT;

CREATE TABLE checks (
  id INTEGER PRIMARY KEY,
  task INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  text TEXT NOT NULL,
  done INTEGER NOT NULL DEFAULT 0,
  pos INTEGER NOT NULL
) STRICT;
CREATE INDEX checks_task ON checks (task);

-- The project as it was before the last change. One row at most.
CREATE TABLE undo (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  -- `projects.rev` right after the change: another change since then ends the way back.
  rev INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;
