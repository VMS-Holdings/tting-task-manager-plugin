CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE purposes (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL UNIQUE, star INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL,
  -- [{"key":"project|user|posted|note|claim|nondeduct","show":"off|shown|required"}], in the order of the screen.
  fields TEXT NOT NULL,
  -- {"receipt":["corp","personal","other"]}: the kinds of card that need this proof. A kind of proof that is not there is not needed.
  proofs TEXT NOT NULL
) STRICT;

CREATE TABLE projects (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL UNIQUE, number TEXT NOT NULL DEFAULT '', start_day TEXT, end_day TEXT,
  open INTEGER NOT NULL DEFAULT 1, color INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Amounts are whole numbers in the smallest unit of the currency. A refund is negative.
CREATE TABLE cards (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0, batch TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'corp' CHECK (kind IN ('corp', 'personal', 'other')),
  day TEXT NOT NULL, time TEXT, shop TEXT NOT NULL,
  issuer TEXT NOT NULL DEFAULT '',
  -- Only the first and last four digits: '2083-****-****-1234'. The whole number is never stored.
  number TEXT NOT NULL DEFAULT '',
  approval TEXT NOT NULL DEFAULT '', amount INTEGER NOT NULL, currency TEXT NOT NULL,
  supply INTEGER, vat INTEGER, abroad INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'approved' CHECK (status IN ('approved', 'canceled', 'purchased')),
  biz_number TEXT NOT NULL DEFAULT '', tax_type TEXT NOT NULL DEFAULT '', trade TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT 'list' CHECK (place IN ('list', 'canceled', 'own')),
  original INTEGER REFERENCES cards(id) ON DELETE SET NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX cards_day ON cards(place, day);
CREATE INDEX cards_original ON cards(original);
CREATE INDEX cards_approval ON cards(approval) WHERE approval <> '';

CREATE TABLE splits (
  id INTEGER PRIMARY KEY, card INTEGER NOT NULL REFERENCES cards(id) ON DELETE CASCADE, pos INTEGER NOT NULL,
  purpose INTEGER REFERENCES purposes(id), project INTEGER REFERENCES projects(id),
  user TEXT NOT NULL DEFAULT '', user_ref TEXT NOT NULL DEFAULT '', posted TEXT, note TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL, supply INTEGER, vat INTEGER,
  -- NULL follows the amount.
  claim INTEGER,
  nondeduct INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'settled', 'excluded'))
) STRICT;
CREATE INDEX splits_card ON splits(card, pos);
CREATE INDEX splits_project ON splits(project);
CREATE INDEX splits_purpose ON splits(purpose);

CREATE TABLE files (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0,
  kind TEXT NOT NULL DEFAULT 'receipt' CHECK (kind IN ('receipt', 'decision', 'approval', 'other')),
  name TEXT NOT NULL DEFAULT '',
  -- Within the data folder. NULL: only the number of a document is known.
  path TEXT, mime TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0, hash TEXT NOT NULL DEFAULT '', pages INTEGER NOT NULL DEFAULT 0,
  doc_number TEXT NOT NULL DEFAULT '', doc_state TEXT CHECK (doc_state IN ('waiting', 'going', 'done')),
  day TEXT, time TEXT, shop TEXT NOT NULL DEFAULT '', amount INTEGER, currency TEXT NOT NULL DEFAULT '', approval TEXT NOT NULL DEFAULT '',
  turn INTEGER NOT NULL DEFAULT 0,
  reading TEXT NOT NULL DEFAULT 'none' CHECK (reading IN ('none', 'waiting', 'reading', 'read', 'failed')),
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_hash ON files(hash) WHERE hash <> '';

CREATE TABLE links (
  file INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE, card INTEGER NOT NULL REFERENCES cards(id) ON DELETE CASCADE,
  pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (file, card)
) STRICT;
CREATE INDEX links_card ON links(card, pos);

CREATE TABLE requests (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1, sample INTEGER NOT NULL DEFAULT 0,
  card INTEGER NOT NULL REFERENCES cards(id) ON DELETE CASCADE,
  -- [{"code":"no_proof","vars":{"proof":"receipt"}}]
  reasons TEXT NOT NULL,
  who TEXT NOT NULL DEFAULT '', who_ref TEXT NOT NULL DEFAULT '', due TEXT NOT NULL, text TEXT NOT NULL DEFAULT '', answer TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'asked' CHECK (state IN ('asked', 'answered', 'solved')),
  at INTEGER NOT NULL, solved_at INTEGER
) STRICT;
CREATE UNIQUE INDEX requests_open ON requests(card) WHERE state <> 'solved';
CREATE INDEX requests_due ON requests(due) WHERE state <> 'solved';

-- A group of suspects a person found to be fine. `seen` is what the cards held then: when it changes, the group is back.
CREATE TABLE cleared (key TEXT PRIMARY KEY, seen TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL) STRICT;

-- Offered, not saved in the card: a person takes it.
CREATE TABLE suggestions (
  card INTEGER PRIMARY KEY REFERENCES cards(id) ON DELETE CASCADE,
  purpose INTEGER REFERENCES purposes(id) ON DELETE CASCADE, project INTEGER REFERENCES projects(id) ON DELETE CASCADE,
  why TEXT NOT NULL DEFAULT '', by TEXT NOT NULL CHECK (by IN ('past', 'model'))
) STRICT;

-- What a change took away, for its undo.
CREATE TABLE undos (token TEXT PRIMARY KEY, at INTEGER NOT NULL, held TEXT NOT NULL) STRICT;
