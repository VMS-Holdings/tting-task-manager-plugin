-- The list of the day. Items that are not on it are earlier articles.
ALTER TABLE items ADD COLUMN listed INTEGER NOT NULL DEFAULT 0;
CREATE INDEX items_listed ON items (listed) WHERE listed = 1;

-- Posts read from the feeds. used = 0: may still be chosen for the list. used = 1: became an item, or was left out for good.
-- data holds the post and what the model said about it, text the body when the feed carried it.
CREATE TABLE posts (
  id TEXT PRIMARY KEY,
  source TEXT NOT NULL,
  added_at TEXT NOT NULL,
  published_at TEXT,
  used INTEGER NOT NULL DEFAULT 0,
  judged INTEGER NOT NULL DEFAULT 0,
  data TEXT NOT NULL,
  text TEXT
) STRICT;
CREATE INDEX posts_pool ON posts (used, source);

-- It held every post a feed ever showed, made or not. Carried over, those posts could never be chosen for the first list.
DROP TABLE seen;

-- What the person did with one article on one local day. source, topic and bucket are what they were that day.
CREATE TABLE views (
  item TEXT NOT NULL,
  day TEXT NOT NULL,
  source TEXT NOT NULL,
  topic TEXT NOT NULL,
  bucket TEXT NOT NULL,
  shown INTEGER NOT NULL DEFAULT 0,
  opens INTEGER NOT NULL DEFAULT 0,
  seconds INTEGER NOT NULL DEFAULT 0,
  progress INTEGER NOT NULL DEFAULT 0,
  short INTEGER NOT NULL DEFAULT 0,
  saved INTEGER NOT NULL DEFAULT 0,
  origin INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (item, day)
) STRICT;
CREATE INDEX views_day ON views (day);

-- Sources taken off: by the plugin because they were hardly read, or by the person. A search does not bring them back.
CREATE TABLE dropped (
  id TEXT PRIMARY KEY,
  at TEXT NOT NULL,
  data TEXT NOT NULL
) STRICT;
