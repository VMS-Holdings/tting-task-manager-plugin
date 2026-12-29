CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- The person's own calendars.
CREATE TABLE lists (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  color TEXT NOT NULL,
  shown INTEGER NOT NULL DEFAULT 1,
  -- 'personal', 'work' or 'leave' for the three that are there from the start, whatever they are called later.
  kind TEXT NOT NULL DEFAULT '',
  pos INTEGER NOT NULL
) STRICT;

CREATE TABLE events (
  id INTEGER PRIMARY KEY,
  list_id INTEGER NOT NULL REFERENCES lists (id),
  title TEXT NOT NULL,
  -- YYYY-MM-DD. The end day is part of the event.
  start_date TEXT NOT NULL,
  end_date TEXT NOT NULL,
  -- HH:MM, both or none. None: all day.
  start_time TEXT,
  end_time TEXT,
  place TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  -- NULL or { every, unit, days, until }
  repeat TEXT,
  -- The first days of the occurrences that were taken out, as a JSON list.
  skip TEXT NOT NULL DEFAULT '[]',
  -- The date of another place this event gets ready for: '<source>|<key>'.
  prepares TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  -- What was saved together is undone together.
  batch TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX events_start ON events (start_date);

-- Made-up dates of other places. The real ones are never kept.
CREATE TABLE sample_dates (
  id INTEGER PRIMARY KEY,
  source TEXT NOT NULL,
  title TEXT NOT NULL,
  date TEXT NOT NULL,
  start_time TEXT,
  end_time TEXT,
  amount INTEGER,
  currency TEXT
) STRICT;
