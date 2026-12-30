CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- AUTOINCREMENT: the app keeps each store's keys under its id, so an id is never used again.
CREATE TABLE stores (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  market TEXT NOT NULL CHECK (market IN ('naver', 'coupang')),
  account TEXT NOT NULL,
  name TEXT NOT NULL,
  places TEXT NOT NULL DEFAULT '{}',
  state TEXT NOT NULL DEFAULT 'ok',
  words TEXT NOT NULL DEFAULT '',
  key_ends TEXT,
  turn INTEGER NOT NULL DEFAULT 1,
  told INTEGER,
  checked_at INTEGER NOT NULL,
  UNIQUE (market, account)
);
