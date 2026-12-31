CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- Charters, liftings of a contract of affreightment and templates. The terms are one JSON document; the columns beside it are what lists look for.
CREATE TABLE contracts (
  id INTEGER PRIMARY KEY,
  v INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL CHECK (kind IN ('tc', 'voyage', 'coa')),
  side TEXT NOT NULL CHECK (side IN ('in', 'out')),
  no TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL,
  -- The name of the template. NULL: a charter.
  template TEXT,
  coa INTEGER REFERENCES contracts (id),
  seq INTEGER,
  firm INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0,
  vessel TEXT NOT NULL DEFAULT '',
  party TEXT NOT NULL DEFAULT '',
  doc TEXT NOT NULL,
  -- The laycan the person has seen the end of.
  laycan_ok TEXT,
  at INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
CREATE INDEX contracts_coa ON contracts (coa, seq);
CREATE INDEX contracts_status ON contracts (status);

-- A number is never given twice, also after its charter is gone.
CREATE TABLE numbers (
  no TEXT PRIMARY KEY COLLATE NOCASE,
  contract INTEGER
) STRICT;

-- Installments of hire that were handled, with the amounts as they were then.
CREATE TABLE turns (
  contract INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('done', 'paid')),
  kept TEXT NOT NULL,
  -- What of the difference to today's terms went into a later installment, in the smallest unit.
  carried INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  PRIMARY KEY (contract, n)
) STRICT;

CREATE TABLE cuts (
  id INTEGER PRIMARY KEY,
  contract INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
  n INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('offhire', 'other')),
  amount TEXT NOT NULL,
  why TEXT NOT NULL,
  -- The installments whose difference this is, as JSON. NULL: written by the person.
  carries TEXT,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX cuts_contract ON cuts (contract, n);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY,
  contract INTEGER REFERENCES contracts (id) ON DELETE CASCADE,
  -- The nomination row of the contract of affreightment it was made from.
  nom TEXT,
  name TEXT NOT NULL,
  base TEXT NOT NULL DEFAULT 'none' CHECK (base IN ('none', 'laycan', 'delivery', 'redelivery')),
  days INTEGER,
  start_days INTEGER,
  date TEXT,
  start TEXT,
  state TEXT NOT NULL DEFAULT 'todo' CHECK (state IN ('todo', 'doing', 'done')),
  important INTEGER NOT NULL DEFAULT 0,
  coordinator TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX tasks_contract ON tasks (contract);

CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  contract INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0,
  -- Where it lies in the data folder. NULL: only an address.
  path TEXT,
  url TEXT,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_contract ON files (contract);

CREATE TABLE views (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  look TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;

CREATE TABLE log (
  id INTEGER PRIMARY KEY,
  contract INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  who TEXT NOT NULL CHECK (who IN ('me', 'ai', 'read')),
  what TEXT NOT NULL,
  was TEXT NOT NULL DEFAULT '',
  now TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX log_contract ON log (contract, id);

-- What was told already, so that nothing is told twice.
CREATE TABLE told (
  key TEXT PRIMARY KEY,
  at INTEGER NOT NULL
) STRICT;

-- Work that must happen once, however often it is asked for.
CREATE TABLE once (
  key TEXT PRIMARY KEY,
  answer TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
