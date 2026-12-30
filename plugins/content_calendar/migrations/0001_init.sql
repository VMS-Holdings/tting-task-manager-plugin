CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE channels (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  service TEXT NOT NULL,
  name TEXT NOT NULL,
  tz TEXT NOT NULL,
  -- Seven days from Monday: [{"on": true, "times": ["09:00"]}]
  schedule TEXT NOT NULL,
  paused INTEGER NOT NULL DEFAULT 0,
  goal INTEGER NOT NULL DEFAULT 0,
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (service, name)
) STRICT;

CREATE TABLE stages (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, pos INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1) STRICT;
CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, color TEXT NOT NULL, sample INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 1) STRICT;

CREATE TABLE files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  mime TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('image', 'video')),
  size INTEGER NOT NULL,
  -- Inside the plugin's data folder.
  path TEXT NOT NULL,
  -- A data address, at most 640 on the long side.
  thumb TEXT,
  w INTEGER, h INTEGER,
  created INTEGER NOT NULL
) STRICT;

CREATE TABLE ideas (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  stage_id INTEGER REFERENCES stages (id) ON DELETE SET NULL,
  pos INTEGER NOT NULL,
  -- JSON lists of ids, in order.
  files TEXT NOT NULL DEFAULT '[]',
  tags TEXT NOT NULL DEFAULT '[]',
  created INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE posts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  status TEXT NOT NULL CHECK (status IN ('draft', 'scheduled', 'posted')),
  at INTEGER,
  -- slot: placed on the channel's schedule and moved with it. custom: the person chose the time.
  mode TEXT NOT NULL DEFAULT 'custom' CHECK (mode IN ('slot', 'custom')),
  grp TEXT NOT NULL,
  idea_id INTEGER,
  tags TEXT NOT NULL DEFAULT '[]',
  -- JSON: {"first": "YYYY-MM-DDTHH:mm", "tz", "every", "unit": "day|week|month", "times", "i"}
  repeat TEXT,
  created INTEGER NOT NULL,
  posted_at INTEGER,
  -- The moment the person was last told about.
  told_at INTEGER,
  -- The person pressed save, so it is not offered again as an unfinished post.
  kept INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  content_rev INTEGER NOT NULL DEFAULT 1,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX posts_at ON posts (status, at);

-- What a post says on each channel. A draft without channels has one row whose channel is null.
CREATE TABLE variants (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  post_id INTEGER NOT NULL REFERENCES posts (id) ON DELETE CASCADE,
  channel_id INTEGER REFERENCES channels (id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  kind TEXT NOT NULL DEFAULT '',
  parts TEXT NOT NULL,
  extra TEXT NOT NULL DEFAULT '{}',
  files TEXT NOT NULL DEFAULT '[]'
) STRICT;
CREATE INDEX variants_post ON variants (post_id, pos);
CREATE INDEX variants_channel ON variants (channel_id);

CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts (id) ON DELETE CASCADE, text TEXT NOT NULL, at INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1) STRICT;
CREATE TABLE templates (id INTEGER PRIMARY KEY AUTOINCREMENT, emoji TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL, created INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1) STRICT;
CREATE TABLE hashtags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, text TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1) STRICT;
CREATE TABLE views (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, data TEXT NOT NULL, pos INTEGER NOT NULL) STRICT;

CREATE TABLE feed_groups (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, pos INTEGER NOT NULL) STRICT;
CREATE TABLE feeds (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  group_id INTEGER NOT NULL REFERENCES feed_groups (id) ON DELETE CASCADE,
  url TEXT NOT NULL UNIQUE,
  title TEXT NOT NULL,
  site TEXT NOT NULL DEFAULT '',
  fetched INTEGER,
  error TEXT
) STRICT;
CREATE TABLE feed_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  feed_id INTEGER NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  summary TEXT NOT NULL,
  url TEXT NOT NULL,
  at INTEGER
) STRICT;
CREATE INDEX feed_items_at ON feed_items (feed_id, at);

-- Rows as they were before a change, for one press of undo.
CREATE TABLE undos (token TEXT PRIMARY KEY, data TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
