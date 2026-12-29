-- Times are milliseconds since 1970. Money is a whole number of hundredths. `sample` marks what the example filled in.
CREATE TABLE requests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'open',
  area TEXT NOT NULL DEFAULT '',
  -- What the AI wrote about the evidence, as JSON. summary_old = 1: the evidence changed after that.
  summary TEXT,
  summary_old INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE companies (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  -- The name without spaces, case and legal form: one company per key.
  key TEXT NOT NULL UNIQUE,
  revenue INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  sample_revenue INTEGER,
  created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE texts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  -- File name, empty for pasted text.
  name TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  -- Rows of a CSV file as JSON, null for plain text.
  rows TEXT,
  person TEXT NOT NULL DEFAULT '',
  company TEXT NOT NULL DEFAULT '',
  -- waiting, reading, done, stopped, failed
  state TEXT NOT NULL DEFAULT 'waiting',
  done INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 1,
  attached TEXT NOT NULL DEFAULT '[]',
  made TEXT NOT NULL DEFAULT '[]',
  hit_rows TEXT NOT NULL DEFAULT '[]',
  dropped INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE proposals (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  -- attach, new
  kind TEXT NOT NULL,
  -- attach: where it goes. new: the request it became.
  request_id INTEGER REFERENCES requests (id) ON DELETE SET NULL,
  made_id INTEGER,
  title TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  area TEXT NOT NULL DEFAULT '',
  reason TEXT NOT NULL DEFAULT '',
  -- waiting, approved, discarded
  state TEXT NOT NULL DEFAULT 'waiting',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX proposals_state ON proposals (state, updated_at);

-- Evidence of a proposal. Approving copies it into `evidence`; it stays here so that the approval can be undone.
CREATE TABLE quotes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  proposal_id INTEGER NOT NULL REFERENCES proposals (id) ON DELETE CASCADE,
  quote TEXT NOT NULL,
  person TEXT NOT NULL DEFAULT '',
  company TEXT NOT NULL DEFAULT '',
  revenue INTEGER,
  priority TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT '',
  text_id INTEGER REFERENCES texts (id) ON DELETE SET NULL,
  row_no INTEGER,
  said_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX quotes_proposal ON quotes (proposal_id);

CREATE TABLE evidence (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id INTEGER NOT NULL REFERENCES requests (id) ON DELETE CASCADE,
  quote TEXT NOT NULL,
  person TEXT NOT NULL DEFAULT '',
  company_id INTEGER REFERENCES companies (id),
  priority TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT '',
  text_id INTEGER REFERENCES texts (id) ON DELETE SET NULL,
  row_no INTEGER,
  proposal_id INTEGER REFERENCES proposals (id) ON DELETE SET NULL,
  said_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX evidence_request ON evidence (request_id);
CREATE INDEX evidence_company ON evidence (company_id);
CREATE INDEX evidence_proposal ON evidence (proposal_id);

CREATE TABLE history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id INTEGER NOT NULL REFERENCES requests (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  -- made, status, merged
  what TEXT NOT NULL,
  was TEXT NOT NULL DEFAULT '',
  now TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX history_request ON history (request_id);
