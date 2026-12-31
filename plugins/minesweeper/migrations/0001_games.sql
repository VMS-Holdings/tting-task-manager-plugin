CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- The newest row is the game on the screen. The one before it stays until the first cell of the new game is opened, to go back to.
CREATE TABLE games (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  level TEXT NOT NULL,
  -- One letter for each cell, row by row. mines: 0 or 1, empty until the first cell is opened. marks: . covered, o open, f flag, x the mine that went off.
  mines TEXT NOT NULL DEFAULT '',
  marks TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'new' CHECK (state IN ('new', 'playing', 'won', 'lost')),
  ms INTEGER NOT NULL DEFAULT 0,
  helped INTEGER NOT NULL DEFAULT 0,
  best INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE results (
  id INTEGER PRIMARY KEY,
  level TEXT NOT NULL,
  won INTEGER NOT NULL,
  ms INTEGER NOT NULL,
  helped INTEGER NOT NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX results_level ON results (level, won, ms);
