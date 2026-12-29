CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- Videos of other people that did far better than usual.
CREATE TABLE refs (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL DEFAULT '',
  creator TEXT NOT NULL DEFAULT '',
  views INTEGER CHECK (views >= 0),
  -- What the videos of that account usually get.
  usual INTEGER CHECK (usual >= 0),
  hook TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT '',
  flow TEXT NOT NULL DEFAULT '',
  format TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;

-- The person's own reels.
CREATE TABLE reels (
  id INTEGER PRIMARY KEY,
  -- Of Instagram. Null when it was written by hand.
  media_id TEXT UNIQUE,
  url TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  posted_at INTEGER NOT NULL,
  hook TEXT NOT NULL DEFAULT '',
  topic TEXT NOT NULL DEFAULT '',
  format TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT '',
  flow TEXT NOT NULL DEFAULT '',
  -- Posted as a trial reel: only people who do not follow see it.
  trial INTEGER NOT NULL DEFAULT 0,
  -- Instagram does not give this one for reels, so it is always written by hand.
  follows INTEGER CHECK (follows >= 0),
  why TEXT NOT NULL DEFAULT '',
  why_by TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;

-- The numbers of a reel at one moment. Reels are compared at the same age, so older ones stay.
CREATE TABLE measures (
  id INTEGER PRIMARY KEY,
  reel_id INTEGER NOT NULL REFERENCES reels (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  views INTEGER CHECK (views >= 0),
  reach INTEGER CHECK (reach >= 0),
  likes INTEGER CHECK (likes >= 0),
  comments INTEGER CHECK (comments >= 0),
  shares INTEGER CHECK (shares >= 0),
  saves INTEGER CHECK (saves >= 0)
) STRICT;
CREATE INDEX measures_reel ON measures (reel_id, at);

CREATE TABLE ideas (
  id INTEGER PRIMARY KEY,
  -- `version`: the reel `from_id` with only `changed` made anew.
  kind TEXT NOT NULL DEFAULT 'idea' CHECK (kind IN ('idea', 'version')),
  -- `suggested`: written by AI and not kept yet.
  state TEXT NOT NULL DEFAULT 'todo' CHECK (state IN ('suggested', 'todo')),
  ref_id INTEGER REFERENCES refs (id) ON DELETE SET NULL,
  from_id INTEGER REFERENCES reels (id) ON DELETE CASCADE,
  changed TEXT CHECK (changed IN ('hook', 'place', 'flow', 'format')),
  title TEXT NOT NULL DEFAULT '',
  hook TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT '',
  flow TEXT NOT NULL DEFAULT '',
  format TEXT NOT NULL DEFAULT '',
  -- Whose video it borrows from. Stays when that video is removed.
  credit TEXT NOT NULL DEFAULT '',
  -- The reel it became.
  reel_id INTEGER UNIQUE REFERENCES reels (id) ON DELETE SET NULL,
  -- The person was told its first numbers are in.
  told INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  CHECK ((kind = 'version') = (changed IS NOT NULL)),
  CHECK (kind = 'idea' OR from_id IS NOT NULL)
) STRICT;
