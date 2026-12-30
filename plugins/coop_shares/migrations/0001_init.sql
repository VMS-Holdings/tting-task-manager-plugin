CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE members (
  id INTEGER PRIMARY KEY,
  no TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  -- Last four digits only.
  phone4 TEXT NOT NULL DEFAULT '',
  -- JSON list of other names this member pays under. Used to suggest, never to link.
  aliases TEXT NOT NULL DEFAULT '[]',
  due TEXT,
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;

-- The register: a member's shares on a day are the sum up to that day.
CREATE TABLE changes (
  id INTEGER PRIMARY KEY,
  member_id INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('join', 'add', 'reduce', 'leave')),
  -- 0 for 'leave', which takes everything left on that day.
  shares INTEGER NOT NULL CHECK (shares >= 0),
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX changes_member ON changes (member_id, date);

CREATE TABLE deposits (
  id INTEGER PRIMARY KEY,
  date TEXT NOT NULL,
  time TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL,
  amount INTEGER NOT NULL CHECK (amount > 0),
  memo TEXT NOT NULL DEFAULT '',
  -- Who decided the parts. NULL: on hold, no parts.
  by TEXT CHECK (by IN ('auto', 'person')),
  -- The member it was linked to before a person put it back on hold. Such a deposit is never linked by itself again.
  returned INTEGER NOT NULL DEFAULT 0,
  returned_from INTEGER,
  -- The payer name this link added to the member's `aliases`, as JSON. Taking the link back takes it out again.
  learned TEXT,
  -- What the model suggested, as JSON. Never counted.
  hint TEXT,
  batch TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX deposits_date ON deposits (date);

-- What a deposit was for. The parts of one deposit add up to its amount.
CREATE TABLE parts (
  id INTEGER PRIMARY KEY,
  deposit_id INTEGER NOT NULL REFERENCES deposits (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('share', 'fee', 'annual', 'other')),
  member_id INTEGER REFERENCES members (id),
  amount INTEGER NOT NULL CHECK (amount > 0),
  note TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX parts_deposit ON parts (deposit_id);
CREATE INDEX parts_member ON parts (member_id);

CREATE TABLE refunds (
  id INTEGER PRIMARY KEY,
  member_id INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  paid INTEGER NOT NULL CHECK (paid >= 0),
  -- The share capital this refund settles. Differs from `paid` only in an ordinary cooperative.
  closed INTEGER NOT NULL CHECK (closed >= 0),
  note TEXT NOT NULL DEFAULT '',
  batch TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX refunds_member ON refunds (member_id);

-- Fees written by hand. Fees that came through the bank are `parts`.
CREATE TABLE fees (
  id INTEGER PRIMARY KEY,
  member_id INTEGER NOT NULL REFERENCES members (id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('fee', 'annual')),
  amount INTEGER NOT NULL CHECK (amount > 0),
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX fees_member ON fees (member_id);

-- Add-only. `vars`, `before` and `after` are JSON.
CREATE TABLE log (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  who TEXT NOT NULL CHECK (who IN ('person', 'assistant', 'auto')),
  act TEXT NOT NULL,
  member_id INTEGER,
  vars TEXT NOT NULL DEFAULT '{}',
  before TEXT,
  after TEXT,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX log_member ON log (member_id);

-- The rows one change touched, before and after, so that it can be taken back while nothing else has touched them.
CREATE TABLE undo (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;
