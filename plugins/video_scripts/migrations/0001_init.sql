CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- `template` anywhere is the key of a built-in one ('free') or 'own:<id>' of the table templates.
CREATE TABLE channels (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  about TEXT NOT NULL DEFAULT '',
  face INTEGER NOT NULL DEFAULT 1,
  url TEXT NOT NULL DEFAULT '',
  title_rules TEXT NOT NULL DEFAULT '',
  min_views INTEGER NOT NULL DEFAULT 3000,
  template TEXT NOT NULL DEFAULT 'free',
  language TEXT NOT NULL,
  length INTEGER NOT NULL DEFAULT 480,
  who_basics TEXT NOT NULL DEFAULT '',
  who_mind TEXT NOT NULL DEFAULT '',
  who_online TEXT NOT NULL DEFAULT '',
  who_life TEXT NOT NULL DEFAULT '',
  who_questions TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE voices (
  id INTEGER PRIMARY KEY,
  channel INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  is_default INTEGER NOT NULL DEFAULT 0,
  -- JSON: the traits by name, all texts.
  traits TEXT NOT NULL DEFAULT '{}',
  -- JSON: up to 5 texts the person writes like.
  writings TEXT NOT NULL DEFAULT '[]',
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX voices_channel ON voices (channel, id);

CREATE TABLE templates (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  about TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL,
  short INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE ideas (
  id INTEGER PRIMARY KEY,
  channel INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  topic TEXT NOT NULL DEFAULT '',
  angle TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  emoji TEXT NOT NULL DEFAULT '',
  length INTEGER,
  template TEXT,
  status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'considering', 'scripted', 'archived')),
  -- What it was before it was put away.
  was TEXT NOT NULL DEFAULT 'new',
  source TEXT NOT NULL CHECK (source IN ('ai', 'manual', 'video', 'channel', 'chat', 'calendar')),
  from_title TEXT NOT NULL DEFAULT '',
  from_channel TEXT NOT NULL DEFAULT '',
  from_url TEXT NOT NULL DEFAULT '',
  from_views INTEGER,
  from_times REAL,
  from_thumb TEXT NOT NULL DEFAULT '',
  other_plugin TEXT NOT NULL DEFAULT '',
  other_id TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX ideas_created ON ideas (channel, status, created DESC, id DESC);
CREATE INDEX ideas_updated ON ideas (status, updated DESC, id DESC);
CREATE UNIQUE INDEX ideas_other ON ideas (other_plugin, other_id) WHERE other_id <> '';

CREATE TABLE scripts (
  id INTEGER PRIMARY KEY,
  channel INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
  idea INTEGER REFERENCES ideas (id) ON DELETE SET NULL,
  title TEXT NOT NULL,
  topic TEXT NOT NULL DEFAULT '',
  angle TEXT NOT NULL DEFAULT '',
  template TEXT NOT NULL DEFAULT 'free',
  language TEXT NOT NULL,
  length INTEGER NOT NULL,
  voice INTEGER REFERENCES voices (id) ON DELETE SET NULL,
  extra TEXT NOT NULL DEFAULT '',
  -- JSON: the planning questions. `asked`: whether they were made once.
  questions TEXT NOT NULL DEFAULT '[]',
  asked INTEGER NOT NULL DEFAULT 0,
  answers TEXT NOT NULL DEFAULT '',
  side TEXT NOT NULL DEFAULT '' CHECK (side IN ('', 'plan', 'script')),
  -- JSON: template, language and length the outline was made with.
  planned TEXT NOT NULL DEFAULT 'null',
  -- JSON: [number, sentence] the person has checked.
  checked TEXT NOT NULL DEFAULT '[]',
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX scripts_updated ON scripts (channel, updated DESC, id DESC);
CREATE INDEX scripts_idea ON scripts (idea);

CREATE TABLE versions (
  id INTEGER PRIMARY KEY,
  script INTEGER NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
  side TEXT NOT NULL CHECK (side IN ('outline', 'script')),
  n INTEGER NOT NULL,
  text TEXT NOT NULL,
  why TEXT NOT NULL CHECK (why IN ('typed', 'made', 'mended', 'voiced', 'restored', 'emptied')),
  -- JSON: the share of each section, for an outline.
  shares TEXT NOT NULL DEFAULT '[]',
  started INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  -- Goes up when the text of this version changes.
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (script, side, n)
) STRICT;

CREATE TABLE messages (
  id INTEGER PRIMARY KEY,
  script INTEGER NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
  who TEXT NOT NULL CHECK (who IN ('me', 'ai')),
  text TEXT NOT NULL,
  picked TEXT NOT NULL DEFAULT '',
  side TEXT NOT NULL DEFAULT 'script',
  old TEXT NOT NULL DEFAULT '',
  new TEXT NOT NULL DEFAULT '',
  swap TEXT NOT NULL DEFAULT '' CHECK (swap IN ('', 'waiting', 'swapped', 'dropped')),
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX messages_script ON messages (script, id);

CREATE TABLE hooks (
  id INTEGER PRIMARY KEY,
  script INTEGER NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
  way TEXT NOT NULL CHECK (way IN ('question', 'story', 'fact')),
  text TEXT NOT NULL,
  used INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX hooks_script ON hooks (script, id);

CREATE TABLE sources (
  id INTEGER PRIMARY KEY,
  channel INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('text', 'web', 'video', 'file', 'wiki')),
  title TEXT NOT NULL,
  url TEXT NOT NULL DEFAULT '',
  text TEXT NOT NULL,
  -- What a script needs of it. `sifted`: '' not yet, 'ai', or 'start' when it is only the beginning of the text.
  facts TEXT NOT NULL DEFAULT '',
  sifted TEXT NOT NULL DEFAULT '' CHECK (sifted IN ('', 'ai', 'start')),
  star INTEGER NOT NULL DEFAULT 0,
  -- The text was longer than what is kept.
  cut INTEGER NOT NULL DEFAULT 0,
  -- Found while a script was written in one go.
  found INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX sources_channel ON sources (channel, star, id);

CREATE TABLE script_sources (
  script INTEGER NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
  source INTEGER NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
  PRIMARY KEY (script, source)
) STRICT, WITHOUT ROWID;
CREATE INDEX script_sources_source ON script_sources (source);

-- One for each script: the last one replaces the one before.
CREATE TABLE jobs (
  script INTEGER PRIMARY KEY REFERENCES scripts (id) ON DELETE CASCADE,
  -- 'all' writes in one go, 'draft' writes the script from its outline, 'voice' works the whole script over.
  kind TEXT NOT NULL CHECK (kind IN ('all', 'draft', 'voice')),
  state TEXT NOT NULL CHECK (state IN ('waiting', 'running', 'stopped', 'failed', 'done')),
  -- JSON: what was asked: research, fresh outline, extra words.
  asked TEXT NOT NULL DEFAULT '{}',
  -- JSON: [{ "step": "read", "state": "left" | "now" | "done" | "skipped" | "failed" }]
  steps TEXT NOT NULL,
  -- JSON: the sections written so far.
  parts TEXT NOT NULL DEFAULT '[]',
  sections INTEGER NOT NULL DEFAULT 0,
  sections_done INTEGER NOT NULL DEFAULT 0,
  started INTEGER NOT NULL,
  ended INTEGER
) STRICT;
