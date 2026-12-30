-- Moments are milliseconds since 1970. Days are local dates written YYYY-MM-DD.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE members (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  photo TEXT NOT NULL,
  leader INTEGER NOT NULL DEFAULT 0,
  limited INTEGER NOT NULL DEFAULT 0,
  hint TEXT NOT NULL DEFAULT '',
  points TEXT NOT NULL DEFAULT '[5,5,5,5,5,5,5]',
  alarm TEXT,
  alarmed TEXT,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE rooms (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE room_members (
  room INTEGER NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
  member INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  PRIMARY KEY (room, member)
) STRICT;

-- With `every` it repeats, with only `due` it is done once, with neither it waits until someone needs it.
CREATE TABLE tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  room INTEGER NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  every INTEGER,
  unit TEXT,
  due TEXT,
  effort INTEGER NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  made INTEGER NOT NULL,
  base INTEGER,
  base_set INTEGER NOT NULL,
  own INTEGER NOT NULL DEFAULT 0,
  rotate INTEGER NOT NULL DEFAULT 0,
  turn INTEGER,
  must INTEGER NOT NULL DEFAULT 0,
  days TEXT,
  months TEXT,
  ended INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX tasks_room ON tasks (room);

CREATE TABLE task_members (
  task INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  member INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  PRIMARY KEY (task, member)
) STRICT;

CREATE TABLE plan (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  member INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0,
  remind TEXT,
  reminded TEXT,
  UNIQUE (task, day)
) STRICT;
CREATE INDEX plan_day ON plan (day);

-- What a person took off a day does not come back to it by itself.
CREATE TABLE skips (
  task INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  PRIMARY KEY (task, day)
) STRICT;

-- The names are kept as they were, so a record can be read after its task or person is gone.
CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task INTEGER REFERENCES tasks (id) ON DELETE SET NULL,
  member INTEGER REFERENCES members (id) ON DELETE SET NULL,
  room INTEGER,
  at INTEGER NOT NULL,
  noted INTEGER NOT NULL,
  points INTEGER NOT NULL,
  waiting INTEGER NOT NULL DEFAULT 0,
  task_name TEXT NOT NULL,
  room_name TEXT NOT NULL,
  member_name TEXT NOT NULL,
  turn_before INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX records_at ON records (at);
CREATE INDEX records_task ON records (task);
