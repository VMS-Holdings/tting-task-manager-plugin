-- Money is a whole number of the smallest unit of the currency. Moments are UTC in milliseconds. Days are YYYY-MM-DD where the person is.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE owners (
  name TEXT PRIMARY KEY,
  plugin TEXT,
  row_id TEXT
) STRICT;

CREATE TABLE stages (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('open', 'won', 'lost')),
  prob INTEGER NOT NULL CHECK (prob BETWEEN 0 AND 100),
  color INTEGER NOT NULL DEFAULT 1,
  pos INTEGER NOT NULL,
  required TEXT NOT NULL DEFAULT '[]',
  folded INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Contacts, companies and deals. A column holds one field of src/fields.rs.
CREATE TABLE records (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('contact', 'company', 'deal')),
  name TEXT, last TEXT, first TEXT, job TEXT, phone TEXT, mobile TEXT, company_text TEXT, role TEXT,
  owner TEXT, lifecycle TEXT, status TEXT, city TEXT, country TEXT, website TEXT, descr TEXT,
  industry TEXT, ctype TEXT, employees INTEGER, revenue INTEGER,
  stage INTEGER REFERENCES stages (id), amount INTEGER, prob INTEGER, close TEXT, dtype TEXT, priority TEXT,
  next_step TEXT, won_reason TEXT, lost_reason TEXT, pos REAL,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  merged_into INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX records_kind ON records (kind, deleted_at);
CREATE INDEX records_stage ON records (stage, pos) WHERE stage IS NOT NULL;

-- Emails of contacts and domains of companies, in lower case.
CREATE TABLE addresses (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  value TEXT NOT NULL,
  main INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX addresses_value ON addresses (value);
CREATE INDEX addresses_record ON addresses (record);

-- Both directions are kept. `main`: `other` is the primary company of `record`.
CREATE TABLE links (
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  other INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  main INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  batch TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (record, other)
) STRICT, WITHOUT ROWID;

CREATE TABLE stage_log (
  id INTEGER PRIMARY KEY,
  deal INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  stage INTEGER NOT NULL,
  in_at INTEGER NOT NULL,
  out_at INTEGER
) STRICT;
CREATE INDEX stage_log_deal ON stage_log (deal);

-- `auto` is a line the plugin wrote: `ev` says what happened, as JSON.
CREATE TABLE activities (
  id INTEGER PRIMARY KEY,
  type TEXT NOT NULL CHECK (type IN ('note', 'call', 'meeting', 'message', 'task', 'auto')),
  body TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL,
  end_at INTEGER,
  outcome TEXT, direction TEXT, subtype TEXT, channel TEXT, owner TEXT,
  title TEXT, task_type TEXT, priority TEXT, due TEXT, due_time TEXT,
  remind INTEGER,
  reminded_at INTEGER,
  done_at INTEGER,
  repeat_every INTEGER, repeat_unit TEXT, series TEXT, series_first TEXT, series_n INTEGER,
  ev TEXT,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX activities_task ON activities (done_at, due) WHERE type = 'task';
CREATE UNIQUE INDEX activities_series ON activities (series, series_n) WHERE series IS NOT NULL;

-- `person`: the contact took part in the call, the meeting or the message.
CREATE TABLE activity_links (
  activity INTEGER NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  person INTEGER NOT NULL DEFAULT 0,
  pinned INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (activity, record)
) STRICT, WITHOUT ROWID;
CREATE INDEX activity_links_record ON activity_links (record);

CREATE TABLE comments (
  id INTEGER PRIMARY KEY,
  activity INTEGER NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
  body TEXT NOT NULL,
  at INTEGER NOT NULL,
  edited_at INTEGER
) STRICT;
CREATE INDEX comments_activity ON comments (activity);

-- The copies are in files/ of the data folder, named by `path`.
CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  record INTEGER REFERENCES records (id) ON DELETE CASCADE,
  activity INTEGER REFERENCES activities (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  path TEXT NOT NULL,
  at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX files_record ON files (record);
CREATE INDEX files_activity ON files (activity);

-- `how`: person, ai, assistant, import or auto. Values are JSON.
CREATE TABLE history (
  id INTEGER PRIMARY KEY,
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  field TEXT NOT NULL,
  old TEXT NOT NULL,
  new TEXT NOT NULL,
  at INTEGER NOT NULL,
  how TEXT NOT NULL,
  batch TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX history_record ON history (record, field, id);
CREATE INDEX history_batch ON history (batch) WHERE batch <> '';

-- What `undo` needs to take one change back, as JSON.
CREATE TABLE undos (
  batch TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;

CREATE TABLE views (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  builtin TEXT,
  name TEXT NOT NULL DEFAULT '',
  data TEXT NOT NULL,
  pos INTEGER NOT NULL
) STRICT;

-- The row of another plugin a company came from.
CREATE TABLE sources (
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  plugin TEXT NOT NULL,
  row_id TEXT NOT NULL,
  PRIMARY KEY (plugin, row_id, record)
) STRICT, WITHOUT ROWID;

CREATE TABLE not_same (
  a INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  b INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  PRIMARY KEY (a, b)
) STRICT, WITHOUT ROWID;

-- The last answer of the model about a record. `what`: summary or next. `seen`: which activities it had read.
CREATE TABLE answers (
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  what TEXT NOT NULL,
  data TEXT NOT NULL,
  seen TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (record, what)
) STRICT, WITHOUT ROWID;

-- Values the person refused, so that the same activity does not suggest them again.
CREATE TABLE refused (
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  activity INTEGER NOT NULL,
  field TEXT NOT NULL,
  PRIMARY KEY (record, activity, field)
) STRICT, WITHOUT ROWID;
