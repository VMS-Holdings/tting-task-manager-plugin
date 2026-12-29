-- One row a minute. `at` is minutes since 1970.
CREATE TABLE samples (
  at INTEGER PRIMARY KEY,
  cpu REAL NOT NULL,
  mem INTEGER NOT NULL,
  mem_total INTEGER NOT NULL,
  disk_read INTEGER NOT NULL,
  disk_written INTEGER NOT NULL,
  net_in INTEGER NOT NULL,
  net_out INTEGER NOT NULL
);
CREATE TABLE apps (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
-- The apps that used the most in that minute.
CREATE TABLE busy (
  at INTEGER NOT NULL,
  app INTEGER NOT NULL REFERENCES apps (id),
  cpu REAL NOT NULL,
  mem INTEGER NOT NULL,
  n INTEGER NOT NULL,
  PRIMARY KEY (at, app)
) WITHOUT ROWID;
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
