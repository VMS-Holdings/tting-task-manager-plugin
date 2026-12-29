-- Quarterly holdings (SEC form 13F) of the managers the person opened, newest quarter and the one before.
CREATE TABLE investors (
  cik TEXT PRIMARY KEY,
  data TEXT NOT NULL
) STRICT;

-- What a CUSIP trades as in the US. An empty ticker: it was looked up and has none.
CREATE TABLE cusips (
  cusip TEXT PRIMARY KEY,
  ticker TEXT NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL
) STRICT;

-- Periodic transaction reports of the US House, one row per filing.
CREATE TABLE house_filings (
  id TEXT PRIMARY KEY,
  filed TEXT NOT NULL,
  member TEXT NOT NULL,
  seat TEXT NOT NULL,
  data TEXT NOT NULL
) STRICT;
CREATE INDEX house_filings_filed ON house_filings (filed DESC, id DESC);

CREATE TABLE house_follows (
  seat TEXT NOT NULL,
  member TEXT NOT NULL,
  PRIMARY KEY (seat, member)
) STRICT;

-- Order sheets for the paper account. status: waiting, done, refused, replaced.
CREATE TABLE orders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  status TEXT NOT NULL,
  created_at TEXT NOT NULL,
  decided_at TEXT,
  data TEXT NOT NULL
) STRICT;
