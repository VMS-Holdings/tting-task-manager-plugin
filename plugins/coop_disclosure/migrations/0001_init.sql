CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE filings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('general', 'general_union', 'social', 'social_union', 'mixed_union')),
  nonprofit INTEGER NOT NULL DEFAULT 1,
  start TEXT NOT NULL,
  end TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'submitted', 'revising', 'revised')),
  submitted_on TEXT,
  no_board INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  -- the smallest number of days left a reminder went out for, and the deadline it was about
  reminded INTEGER,
  reminded_due TEXT,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE cells (
  filing INTEGER NOT NULL REFERENCES filings (id),
  item TEXT NOT NULL,
  side TEXT NOT NULL CHECK (side IN ('approved', 'book', 'roster', 'result', 'only')),
  value INTEGER NOT NULL,
  unit INTEGER NOT NULL DEFAULT 1,
  doc TEXT NOT NULL DEFAULT '',
  spot TEXT NOT NULL DEFAULT '',
  around TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL DEFAULT 'person',
  ver INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (filing, item, side)
) STRICT, WITHOUT ROWID;

-- side: the source that was chosen, 'other' for a value of the person's own, 'ack' for a difference looked at and left.
CREATE TABLE decisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  item TEXT NOT NULL,
  side TEXT NOT NULL,
  value INTEGER,
  reason TEXT NOT NULL DEFAULT '',
  stamp TEXT NOT NULL,
  day TEXT NOT NULL,
  live INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX decisions_of ON decisions (filing, item);

CREATE TABLE texts (
  filing INTEGER NOT NULL REFERENCES filings (id),
  key TEXT NOT NULL,
  value TEXT NOT NULL,
  doc TEXT NOT NULL DEFAULT '',
  spot TEXT NOT NULL DEFAULT '',
  ver INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (filing, key)
) STRICT, WITHOUT ROWID;

CREATE TABLE officers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  post TEXT NOT NULL CHECK (post IN ('chair', 'director', 'auditor')),
  name TEXT NOT NULL,
  career TEXT NOT NULL DEFAULT '',
  employee INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX officers_of ON officers (filing);

CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  kind TEXT NOT NULL CHECK (kind IN ('history', 'community', 'oversight')),
  day TEXT NOT NULL,
  body TEXT NOT NULL,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX records_of ON records (filing);

CREATE TABLE meetings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  side TEXT NOT NULL CHECK (side IN ('minutes', 'activity')),
  kind TEXT NOT NULL CHECK (kind IN ('general', 'delegates', 'board', 'other')),
  day TEXT NOT NULL,
  time TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT '',
  total INTEGER,
  present INTEGER,
  decided TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  plan_ok INTEGER NOT NULL DEFAULT 0,
  closing_ok INTEGER NOT NULL DEFAULT 0,
  waived TEXT NOT NULL DEFAULT '',
  doc TEXT NOT NULL DEFAULT '',
  spot TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL DEFAULT 'person',
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX meetings_of ON meetings (filing);

CREATE TABLE tables (
  filing INTEGER NOT NULL REFERENCES filings (id),
  type TEXT NOT NULL CHECK (type IN ('local', 'service', 'jobs', 'entrusted', 'benefit')),
  basis TEXT NOT NULL CHECK (basis IN ('cost', 'people', 'hours', 'times', 'wages', 'heads')),
  live INTEGER NOT NULL DEFAULT 1,
  ver INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (filing, type)
) STRICT, WITHOUT ROWID;

-- Its numbers are in cells, as biz.<id>.plan and biz.<id>.done.
CREATE TABLE businesses (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  type TEXT NOT NULL,
  main INTEGER NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX businesses_of ON businesses (filing);

CREATE TABLE attachments (
  filing INTEGER NOT NULL REFERENCES filings (id),
  key TEXT NOT NULL,
  ready INTEGER NOT NULL DEFAULT 0,
  file TEXT NOT NULL DEFAULT '',
  cleaned INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  ver INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (filing, key)
) STRICT, WITHOUT ROWID;

CREATE TABLE checks (
  filing INTEGER NOT NULL REFERENCES filings (id),
  key TEXT NOT NULL,
  PRIMARY KEY (filing, key)
) STRICT, WITHOUT ROWID;

CREATE TABLE revisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  filing INTEGER NOT NULL REFERENCES filings (id),
  day TEXT NOT NULL,
  reason TEXT NOT NULL,
  changed TEXT NOT NULL DEFAULT '[]'
) STRICT;
CREATE INDEX revisions_of ON revisions (filing);

-- The last answer of another plugin, shown with its day until the person takes it.
CREATE TABLE offers (
  filing INTEGER NOT NULL REFERENCES filings (id),
  item TEXT NOT NULL,
  plugin TEXT NOT NULL,
  value INTEGER NOT NULL,
  more INTEGER NOT NULL DEFAULT 0,
  day TEXT NOT NULL,
  PRIMARY KEY (filing, item)
) STRICT, WITHOUT ROWID;
