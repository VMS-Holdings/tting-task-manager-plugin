CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE templates (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  subject TEXT NOT NULL,
  body TEXT NOT NULL
) STRICT;

CREATE TABLE ships (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  -- `name` in lower case without the space around it: no two ships share one.
  name_key TEXT NOT NULL UNIQUE,
  short TEXT NOT NULL,
  company TEXT NOT NULL DEFAULT '',
  imo TEXT NOT NULL DEFAULT '',
  -- 1: reports are written on this computer. 0: they are only received.
  own INTEGER NOT NULL DEFAULT 1,
  -- The form of its report numbers: src/number.rs.
  numbering TEXT NOT NULL DEFAULT '{company}-{ship}-{YYYYMM}-{0000}',
  -- Propeller pitch in mm.
  pitch INTEGER,
  -- JSON list of names.
  fuels TEXT NOT NULL,
  mail_to TEXT NOT NULL DEFAULT '',
  mail_lang TEXT NOT NULL DEFAULT 'en',
  template_id INTEGER REFERENCES templates (id) ON DELETE SET NULL,
  master TEXT NOT NULL DEFAULT '',
  chief TEXT NOT NULL DEFAULT '',
  author TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- The last count given out, for each ship and period. It never goes back, so a deleted number is not used again.
CREATE TABLE counters (
  ship_id INTEGER NOT NULL REFERENCES ships (id) ON DELETE CASCADE,
  -- The date as it stands in the number, '' in a number without one.
  period TEXT NOT NULL,
  n INTEGER NOT NULL,
  PRIMARY KEY (ship_id, period)
) STRICT;

CREATE TABLE reports (
  id INTEGER PRIMARY KEY,
  uuid TEXT NOT NULL UNIQUE,
  ship_id INTEGER NOT NULL REFERENCES ships (id) ON DELETE CASCADE,
  number TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('dep', 'noon', 'arr')),
  -- JSON, by the keys and units of src/model.rs. A key that is not there is an empty field.
  fields TEXT NOT NULL,
  -- JSON list of the keys filled in by the plugin and not touched since.
  auto TEXT NOT NULL DEFAULT '[]',
  -- JSON: warnings the person said are right, each with the values it was about.
  accepted TEXT NOT NULL DEFAULT '{}',
  -- `fields.voyage_no` in lower case.
  voyage_key TEXT NOT NULL DEFAULT '',
  -- The time that orders the reports, UTC minutes. NULL: not known yet.
  base_at INTEGER,
  -- The day of `base_at` where the ship was, YYYY-MM-DD.
  base_day TEXT,
  status TEXT NOT NULL CHECK (status IN ('draft', 'sent', 'changed', 'got')),
  edits INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  changed_at INTEGER NOT NULL,
  received_at INTEGER,
  deleted_at INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX reports_by_time ON reports (ship_id, base_at, id) WHERE deleted_at IS NULL;
CREATE INDEX reports_by_voyage ON reports (ship_id, voyage_key, base_at) WHERE deleted_at IS NULL;
CREATE INDEX reports_by_number ON reports (ship_id, number);
CREATE INDEX reports_unsent ON reports (ship_id, status) WHERE deleted_at IS NULL;
CREATE INDEX reports_deleted ON reports (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE sends (
  id INTEGER PRIMARY KEY,
  report_id INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  how TEXT NOT NULL CHECK (how IN ('text', 'file')),
  -- Reports that went out together share it, and how many they were.
  batch INTEGER NOT NULL,
  batch_size INTEGER NOT NULL,
  -- `fields` as they were sent.
  fields TEXT NOT NULL
) STRICT;
CREATE INDEX sends_by_report ON sends (report_id, id);
CREATE INDEX sends_by_batch ON sends (batch);
CREATE INDEX sends_by_time ON sends (at);

CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  report_id INTEGER NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  mime TEXT NOT NULL,
  size INTEGER NOT NULL,
  -- Below the data folder: files/<name>.
  path TEXT NOT NULL
) STRICT;
CREATE INDEX files_by_report ON files (report_id);
