CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- AUTOINCREMENT everywhere: an id that was taken away is not given again, so that an undo never lands on a newer row.
CREATE TABLE meetings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('regular', 'special', 'delegates', 'board')),
  name TEXT NOT NULL,
  date TEXT,
  time TEXT,
  place TEXT NOT NULL DEFAULT '',
  base_date TEXT,
  notice_date TEXT,
  chair TEXT NOT NULL DEFAULT '',
  clerk TEXT NOT NULL DEFAULT '',
  open INTEGER NOT NULL DEFAULT 0,
  -- Copied from the co-op's rules when the meeting is made, so that a later change does not touch it.
  rules TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  final INTEGER NOT NULL DEFAULT 0,
  failed INTEGER NOT NULL DEFAULT 0,
  final_at INTEGER,
  -- The minutes as they were made final, in both readings.
  final_text TEXT,
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX meetings_date ON meetings (date);

-- Each meeting has its own copy of the roster.
CREATE TABLE members (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  no TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'person' CHECK (kind IN ('person', 'group')),
  rep TEXT NOT NULL DEFAULT '',
  contact TEXT NOT NULL DEFAULT '',
  joined TEXT,
  left_on TEXT,
  status TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'pending')),
  role TEXT NOT NULL DEFAULT '' CHECK (role IN ('', 'chair', 'director', 'auditor')),
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX members_meeting ON members (meeting, name);
CREATE UNIQUE INDEX members_no ON members (meeting, no) WHERE no <> '';

CREATE TABLE proxies (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  principal TEXT NOT NULL,
  principal_no TEXT NOT NULL DEFAULT '',
  holder TEXT NOT NULL,
  holder_no TEXT NOT NULL DEFAULT '',
  relation TEXT NOT NULL DEFAULT 'unknown' CHECK (relation IN ('member', 'family', 'unknown')),
  paper INTEGER NOT NULL DEFAULT 0,
  given_date TEXT,
  given_time TEXT,
  revoked INTEGER NOT NULL DEFAULT 0,
  revoked_on TEXT,
  memo TEXT NOT NULL DEFAULT '',
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX proxies_meeting ON proxies (meeting);

CREATE TABLE attends (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  name TEXT NOT NULL,
  no TEXT NOT NULL DEFAULT '',
  how TEXT NOT NULL DEFAULT 'direct' CHECK (how IN ('direct', 'proxy')),
  role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('member', 'guest')),
  memo TEXT NOT NULL DEFAULT '',
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX attends_meeting ON attends (meeting);

-- What a person settled about one record, with the reasons there were at that moment.
CREATE TABLE decisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  target TEXT NOT NULL CHECK (target IN ('attend', 'proxy', 'member')),
  of_id INTEGER NOT NULL,
  choice TEXT NOT NULL,
  member INTEGER,
  reasons TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL,
  UNIQUE (target, of_id)
) STRICT;
CREATE INDEX decisions_meeting ON decisions (meeting);

CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  pos INTEGER NOT NULL,
  title TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('report', 'vote', 'discuss', 'other')),
  rule TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  yes INTEGER,
  no INTEGER,
  abstain INTEGER,
  -- Ids of members who take no part in this vote.
  excluded TEXT NOT NULL DEFAULT '[]',
  excluded_why TEXT NOT NULL DEFAULT '',
  attach TEXT NOT NULL DEFAULT '[]',
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX items_meeting ON items (meeting, pos);

CREATE TABLE accounts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  side TEXT NOT NULL CHECK (side IN ('before', 'after')),
  pos INTEGER NOT NULL,
  section TEXT NOT NULL DEFAULT '',
  item TEXT NOT NULL,
  amount INTEGER NOT NULL,
  -- On a line of `after`: the line of `before` a person said is the same.
  pair INTEGER,
  v INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX accounts_meeting ON accounts (meeting, side, pos);

-- Only what a person or the model wrote. Everything else in the minutes is made from the records each time.
CREATE TABLE paragraphs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  key TEXT NOT NULL,
  after_key TEXT,
  text TEXT,
  by TEXT NOT NULL DEFAULT 'user' CHECK (by IN ('user', 'ai')),
  skip INTEGER NOT NULL DEFAULT 0,
  UNIQUE (meeting, key)
) STRICT;

CREATE TABLE signers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting INTEGER NOT NULL,
  member INTEGER,
  name TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('chair', 'member', 'director')),
  signed INTEGER NOT NULL DEFAULT 0,
  signed_on TEXT
) STRICT;
CREATE INDEX signers_meeting ON signers (meeting);

CREATE TABLE confirms (
  meeting INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('quorum', 'sign')),
  by_name TEXT NOT NULL,
  at INTEGER NOT NULL,
  -- The numbers that were confirmed. When they are others, it has to be confirmed again.
  numbers TEXT NOT NULL,
  PRIMARY KEY (meeting, kind)
) STRICT;

-- Rows as they were before a change, to take it back. Kept for a day.
CREATE TABLE undo (
  id TEXT PRIMARY KEY,
  meeting INTEGER,
  rows TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
