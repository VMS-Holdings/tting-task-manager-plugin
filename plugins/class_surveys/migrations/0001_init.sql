-- Days are 'YYYY-MM-DD' without a time. A NULL vessel_id is the company itself. Every row the person can edit has a `rev`.
CREATE TABLE vessels (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL, imo TEXT, kind TEXT NOT NULL DEFAULT 'other', class TEXT, flag TEXT, built TEXT, gt INTEGER, note TEXT NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX vessels_imo ON vessels (imo) WHERE imo IS NOT NULL;

CREATE TABLE fleets (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL, vessels TEXT NOT NULL DEFAULT '[]'
);

-- `newer_id`: the version that took its place. Its items are left out of states, the schedule and notices.
CREATE TABLE certs (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  vessel_id INTEGER, kind TEXT NOT NULL, custom TEXT, form TEXT NOT NULL DEFAULT 'full', number TEXT NOT NULL DEFAULT '', issuer TEXT NOT NULL DEFAULT '',
  issued TEXT, expires TEXT, cycle TEXT, cycle_manual INTEGER NOT NULL DEFAULT 0, extended TEXT, note TEXT NOT NULL DEFAULT '', newer_id INTEGER
);
CREATE INDEX certs_vessel ON certs (vessel_id);

-- `path` is inside the data folder. A file goes from the disk only at the next start, so taking a delete back still finds it.
CREATE TABLE cert_files (
  id INTEGER PRIMARY KEY AUTOINCREMENT, cert_id INTEGER NOT NULL, name TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL
);
CREATE INDEX cert_files_cert ON cert_files (cert_id);

-- kind: annual, intermediate, periodical, renewal, audit_annual, audit_mid, bottom, other. handled: open, done, covered, norecord, waiting.
CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  vessel_id INTEGER, cert_id INTEGER, kind TEXT NOT NULL, nth INTEGER, name TEXT, opens TEXT, base TEXT, due TEXT, gap_from TEXT, gap_to TEXT,
  manual INTEGER NOT NULL DEFAULT 0, recheck INTEGER NOT NULL DEFAULT 0, repeat_months INTEGER, last_on TEXT, handled TEXT NOT NULL DEFAULT 'open', done_on TEXT
);
CREATE INDEX items_vessel ON items (vessel_id);
CREATE INDEX items_cert ON items (cert_id);

-- status: requested, ongoing, done, canceled. prep: [{"text","done"}].
CREATE TABLE bookings (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  vessel_id INTEGER, status TEXT NOT NULL DEFAULT 'requested', office TEXT NOT NULL DEFAULT '', port TEXT NOT NULL DEFAULT '', arrive TEXT, depart TEXT,
  attend TEXT, attend_end TEXT, time TEXT, mail_to TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
  subject TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', letter_lang TEXT NOT NULL DEFAULT 'en', letter_edited INTEGER NOT NULL DEFAULT 0, prep TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX bookings_vessel ON bookings (vessel_id);
CREATE TABLE booking_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT, booking_id INTEGER NOT NULL, item_id INTEGER NOT NULL, UNIQUE (booking_id, item_id)
);
CREATE INDEX booking_items_item ON booking_items (item_id);

CREATE TABLE ports (
  id INTEGER PRIMARY KEY AUTOINCREMENT, rev INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0,
  vessel_id INTEGER NOT NULL, port TEXT NOT NULL, arrive TEXT NOT NULL, depart TEXT NOT NULL, note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX ports_vessel ON ports (vessel_id);

-- `mark` names the item or booking, the reason and the due day: the same notice comes once.
CREATE TABLE notices (
  id INTEGER PRIMARY KEY AUTOINCREMENT, mark TEXT NOT NULL UNIQUE, why TEXT NOT NULL, item_id INTEGER, booking_id INTEGER, vessel_id INTEGER, port TEXT, n INTEGER,
  day TEXT NOT NULL, read INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- One change that can be taken back: the rows before and after it, [{"table","id","before","after"}].
CREATE TABLE undo (id INTEGER PRIMARY KEY AUTOINCREMENT, created_at TEXT NOT NULL, rows TEXT NOT NULL);
