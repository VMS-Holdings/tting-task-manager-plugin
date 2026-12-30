CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

CREATE TABLE folders (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, parent INTEGER REFERENCES folders(id), ord INTEGER NOT NULL DEFAULT 0,
  basic INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
-- `key` names a type that came with the plugin: use, work, nda, lease, labor, supply, loan, etc.
CREATE TABLE types (
  id INTEGER PRIMARY KEY, key TEXT NOT NULL DEFAULT '', name TEXT NOT NULL, ord INTEGER NOT NULL DEFAULT 0
) STRICT;
-- Fields the person added. Their key everywhere else is `f<id>`.
CREATE TABLE fields (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, by TEXT NOT NULL, about TEXT NOT NULL DEFAULT '',
  scope TEXT NOT NULL, scope_id INTEGER, options TEXT NOT NULL DEFAULT '[]', ord INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- state: busy (being read), fail, wait (to be checked), ok (registered)
CREATE TABLE contracts (
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, folder INTEGER NOT NULL REFERENCES folders(id), type INTEGER NOT NULL REFERENCES types(id),
  state TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', ended INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL, changed INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
-- One value of one field, and where it came from. `more` holds what a value needs besides itself: currency, notice terms.
CREATE TABLE vals (
  contract INTEGER NOT NULL REFERENCES contracts(id) ON DELETE CASCADE, key TEXT NOT NULL, value TEXT NOT NULL, more TEXT NOT NULL DEFAULT '{}',
  by TEXT NOT NULL, file INTEGER, quote TEXT NOT NULL DEFAULT '', doubt INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL,
  PRIMARY KEY (contract, key)
) STRICT, WITHOUT ROWID;
-- kind: up (a file that was put in), text (written here), renew (what a renewal left)
CREATE TABLE files (
  id INTEGER PRIMARY KEY, contract INTEGER NOT NULL REFERENCES contracts(id) ON DELETE CASCADE, kind TEXT NOT NULL,
  title TEXT NOT NULL, label TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', path TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0,
  hash TEXT NOT NULL DEFAULT '', pages INTEGER NOT NULL DEFAULT 0, doc TEXT NOT NULL DEFAULT '{"b":[]}', text TEXT NOT NULL DEFAULT '',
  ord INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_contract ON files(contract);
CREATE INDEX files_hash ON files(hash);
CREATE TABLE logs (
  id INTEGER PRIMARY KEY, contract INTEGER NOT NULL REFERENCES contracts(id) ON DELETE CASCADE, at INTEGER NOT NULL, by TEXT NOT NULL, what TEXT NOT NULL
) STRICT;
CREATE INDEX logs_contract ON logs(contract);

-- Files on their way in: kept in `up/` until something takes them.
CREATE TABLE ups (id INTEGER PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0, hash TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL) STRICT;
CREATE TABLE imports (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, options TEXT NOT NULL) STRICT;
CREATE TABLE import_files (
  id INTEGER PRIMARY KEY, import INTEGER NOT NULL REFERENCES imports(id) ON DELETE CASCADE, up INTEGER, name TEXT NOT NULL,
  state TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', contract INTEGER
) STRICT;

-- kind: before, regular, event. `plan` is what the form holds.
CREATE TABLE alerts (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1, plan TEXT NOT NULL, why TEXT NOT NULL DEFAULT '',
  since INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE sent (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, alert INTEGER, title TEXT NOT NULL, test INTEGER NOT NULL DEFAULT 0, late INTEGER NOT NULL DEFAULT 0, body TEXT NOT NULL) STRICT;
-- What went out once does not go out again, whatever the clock says.
CREATE TABLE fired (what TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE rules (id INTEGER PRIMARY KEY, name TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1, plan TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', since INTEGER NOT NULL) STRICT;
-- A contract to renew or end. state: wait, done. way: renew, end, other
CREATE TABLE works (
  id INTEGER PRIMARY KEY, contract INTEGER NOT NULL REFERENCES contracts(id) ON DELETE CASCADE, rule INTEGER, rule_name TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL,
  due TEXT NOT NULL DEFAULT '', opinion TEXT NOT NULL DEFAULT 'null', state TEXT NOT NULL DEFAULT 'wait', way TEXT NOT NULL DEFAULT '', by TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', old_end TEXT NOT NULL DEFAULT '', new_end TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL
) STRICT;
CREATE TABLE holidays (country TEXT NOT NULL, year INTEGER NOT NULL, days TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (country, year)) STRICT;

-- since: when this round of the review began; what was said before belongs to an older one
CREATE TABLE reviews (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'open', contract INTEGER REFERENCES contracts(id) ON DELETE SET NULL,
  topic TEXT NOT NULL DEFAULT 'etc', step TEXT NOT NULL DEFAULT 'mode', answers TEXT NOT NULL DEFAULT '{}', parties TEXT NOT NULL DEFAULT '[]',
  doc TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1, dirty INTEGER NOT NULL DEFAULT 0, summary TEXT NOT NULL DEFAULT '', checks TEXT NOT NULL DEFAULT 'null',
  changed INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0, since INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE versions (
  id INTEGER PRIMARY KEY, review INTEGER NOT NULL REFERENCES reviews(id) ON DELETE CASCADE, n INTEGER NOT NULL, name TEXT NOT NULL, who TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '', doc TEXT NOT NULL, found INTEGER NOT NULL DEFAULT 0, applied INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, UNIQUE (review, n)
) STRICT;
CREATE TABLE issues (
  id INTEGER PRIMARY KEY, review INTEGER NOT NULL REFERENCES reviews(id) ON DELETE CASCADE, ord INTEGER NOT NULL, risk TEXT NOT NULL, title TEXT NOT NULL,
  place TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL, old TEXT NOT NULL DEFAULT '', new TEXT NOT NULL DEFAULT '', options TEXT NOT NULL DEFAULT '[]', chosen TEXT NOT NULL DEFAULT '',
  problem TEXT NOT NULL DEFAULT '', advice TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT 'open', reason TEXT NOT NULL DEFAULT '', comment TEXT NOT NULL DEFAULT '',
  undo TEXT NOT NULL DEFAULT 'null', by TEXT NOT NULL, judged INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX issues_review ON issues(review);

CREATE TABLE drafts (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, form TEXT NOT NULL DEFAULT '', answers TEXT NOT NULL DEFAULT '{}', doc TEXT NOT NULL, free INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1, changed INTEGER NOT NULL, sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- kind: ask (about contracts), draft (writing one by talking)
CREATE TABLE chats (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, scope TEXT NOT NULL DEFAULT '{}', title TEXT NOT NULL, doc TEXT NOT NULL DEFAULT 'null', at INTEGER NOT NULL) STRICT;
CREATE TABLE turns (id INTEGER PRIMARY KEY, chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, who TEXT NOT NULL, text TEXT NOT NULL, more TEXT NOT NULL DEFAULT '{}', at INTEGER NOT NULL) STRICT;

-- Work of the model that goes on behind the screen. state: run, ok, fail, stop, lost (the app was closed)
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, ref INTEGER, input TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'run', step INTEGER NOT NULL DEFAULT 0, steps INTEGER NOT NULL DEFAULT 1,
  result TEXT NOT NULL DEFAULT 'null', error TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL
) STRICT;
