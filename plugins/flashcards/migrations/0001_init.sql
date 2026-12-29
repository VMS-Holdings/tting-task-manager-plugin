CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- AUTOINCREMENT: an open round and an approval card keep ids, so the id of a removed row must not come back.
CREATE TABLE decks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('word', 'term')),
  at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE cards (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  deck_id INTEGER NOT NULL REFERENCES decks (id) ON DELETE CASCADE,
  front TEXT NOT NULL,
  back TEXT NOT NULL,
  example TEXT NOT NULL DEFAULT '',
  -- The front as it is compared: two cards of a deck with the same key are duplicates.
  front_key TEXT NOT NULL,
  back_ai INTEGER NOT NULL DEFAULT 0,
  example_ai INTEGER NOT NULL DEFAULT 0,
  box INTEGER NOT NULL DEFAULT 1 CHECK (box BETWEEN 1 AND 5),
  due TEXT NOT NULL,
  at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX cards_front ON cards (deck_id, front_key);
CREATE INDEX cards_due ON cards (due);

CREATE TABLE answers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  card_id INTEGER NOT NULL REFERENCES cards (id) ON DELETE CASCADE,
  session TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL,
  -- The date on this computer when it was answered.
  day TEXT NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('forward', 'reverse')),
  method TEXT NOT NULL CHECK (method IN ('write', 'flip')),
  said TEXT NOT NULL DEFAULT '',
  -- NULL: nobody has decided yet.
  verdict TEXT CHECK (verdict IN ('right', 'wrong')),
  decided_by TEXT CHECK (decided_by IN ('match', 'ai', 'person')),
  -- What the model said. `why` and `hint` belong to it, so they show only while the verdict is the same.
  ai_verdict TEXT CHECK (ai_verdict IN ('right', 'wrong')),
  why TEXT NOT NULL DEFAULT '',
  hint TEXT NOT NULL DEFAULT '',
  -- 1: the card was due, so the answer moves its box. 0: practice.
  review INTEGER NOT NULL,
  box_before INTEGER NOT NULL,
  due_before TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX answers_card ON answers (card_id, id);
CREATE INDEX answers_day ON answers (day);

-- Cards made from a text, not in a deck yet. There is one list at a time; how far it is is in `settings`.
CREATE TABLE proposals (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  front TEXT NOT NULL,
  back TEXT NOT NULL,
  example TEXT NOT NULL DEFAULT '',
  quote TEXT NOT NULL DEFAULT '',
  front_key TEXT NOT NULL,
  back_ai INTEGER NOT NULL DEFAULT 0,
  example_ai INTEGER NOT NULL DEFAULT 0,
  chosen INTEGER NOT NULL DEFAULT 1,
  duplicate INTEGER NOT NULL DEFAULT 0,
  -- What `chosen` was when the line became a duplicate, for when it is none any more.
  before INTEGER NOT NULL DEFAULT 1,
  -- 1: a person corrected it, so it is theirs even when the text was the sample's.
  edited INTEGER NOT NULL DEFAULT 0
) STRICT;
