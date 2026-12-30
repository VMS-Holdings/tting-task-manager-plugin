CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE projects (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL, year INTEGER NOT NULL, start TEXT NOT NULL, "end" TEXT NOT NULL,
  taxed INTEGER NOT NULL DEFAULT 1, purpose TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0, due_months INTEGER NOT NULL DEFAULT 2,
  alloc_mode TEXT NOT NULL DEFAULT 'auto', alloc_unit INTEGER NOT NULL DEFAULT 1,
  -- JSON: {kind: total}, the settlement amounts and the public purchase limits.
  funds TEXT NOT NULL DEFAULT '{}', settle TEXT NOT NULL DEFAULT '{}', limits TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL
);

CREATE TABLE budget_lines (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  code TEXT NOT NULL DEFAULT '', category TEXT NOT NULL, item TEXT NOT NULL, basis TEXT NOT NULL DEFAULT '',
  next_month INTEGER NOT NULL DEFAULT 0, base TEXT NOT NULL DEFAULT '{}', position INTEGER NOT NULL DEFAULT 0,
  UNIQUE (project_id, category, item)
);

CREATE TABLE changes (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  reason TEXT NOT NULL, state TEXT NOT NULL, date TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL
);
CREATE TABLE change_rows (
  change_id INTEGER NOT NULL REFERENCES changes (id) ON DELETE CASCADE,
  line_id INTEGER NOT NULL REFERENCES budget_lines (id), delta TEXT NOT NULL,
  PRIMARY KEY (change_id, line_id)
);

CREATE TABLE evidences (
  id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  kind TEXT NOT NULL DEFAULT '', number TEXT NOT NULL DEFAULT '', date TEXT NOT NULL DEFAULT '', issued TEXT NOT NULL DEFAULT '',
  amount INTEGER, subs TEXT NOT NULL DEFAULT '[]', sub_text TEXT NOT NULL DEFAULT ''
);
CREATE INDEX evidences_of ON evidences (project_id, kind, number);

CREATE TABLE expenses (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  evidence_id INTEGER NOT NULL REFERENCES evidences (id),
  state TEXT NOT NULL DEFAULT 'draft', submitted_on TEXT NOT NULL DEFAULT '',
  purpose TEXT NOT NULL DEFAULT '', vendor TEXT NOT NULL DEFAULT '', vendor_type TEXT NOT NULL DEFAULT '',
  biz_no TEXT NOT NULL DEFAULT '', sector TEXT NOT NULL DEFAULT '',
  pay_method TEXT NOT NULL DEFAULT '', holder TEXT NOT NULL DEFAULT '', paid TEXT NOT NULL DEFAULT '',
  contracted TEXT NOT NULL DEFAULT '', delivered TEXT NOT NULL DEFAULT '', contract_kind TEXT NOT NULL DEFAULT '',
  withholding INTEGER NOT NULL DEFAULT 0, asset INTEGER NOT NULL DEFAULT 0, memo TEXT NOT NULL DEFAULT '',
  batch TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL
);
CREATE INDEX expenses_of ON expenses (project_id, state);
CREATE INDEX expenses_evidence ON expenses (evidence_id);

CREATE TABLE expense_lines (
  id INTEGER PRIMARY KEY, expense_id INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  position INTEGER NOT NULL, line_id INTEGER REFERENCES budget_lines (id),
  goods TEXT NOT NULL DEFAULT '', supply INTEGER NOT NULL DEFAULT 0, vat INTEGER NOT NULL DEFAULT 0,
  auto INTEGER NOT NULL DEFAULT 1, funds TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX expense_lines_of ON expense_lines (expense_id, position);
CREATE INDEX expense_lines_line ON expense_lines (line_id);

CREATE TABLE refunds (
  id INTEGER PRIMARY KEY, expense_id INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  line_id INTEGER NOT NULL REFERENCES expense_lines (id) ON DELETE CASCADE,
  supply INTEGER NOT NULL, vat INTEGER NOT NULL, funds TEXT NOT NULL,
  reason TEXT NOT NULL, date TEXT NOT NULL, fee INTEGER NOT NULL DEFAULT 0, received TEXT NOT NULL DEFAULT ''
);
CREATE INDEX refunds_of ON refunds (expense_id);

CREATE TABLE files (
  id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  name TEXT NOT NULL, size INTEGER NOT NULL, sha256 TEXT NOT NULL,
  -- Below the plugin's data folder.
  path TEXT NOT NULL, label TEXT NOT NULL DEFAULT 'etc', shared INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL
);
CREATE INDEX files_of ON files (project_id, sha256);
CREATE TABLE expense_files (
  expense_id INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  file_id INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
  PRIMARY KEY (expense_id, file_id)
);
CREATE INDEX expense_files_file ON expense_files (file_id);

CREATE TABLE reviews (
  id INTEGER PRIMARY KEY, rev INTEGER NOT NULL DEFAULT 1,
  expense_id INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  round INTEGER NOT NULL, state TEXT NOT NULL, disallowed INTEGER NOT NULL DEFAULT 0, content TEXT NOT NULL DEFAULT '',
  date TEXT NOT NULL DEFAULT '', ours TEXT NOT NULL DEFAULT '', action TEXT NOT NULL DEFAULT '', todos TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);
CREATE INDEX reviews_of ON reviews (expense_id, round);

CREATE TABLE rules (
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE, rule TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1, "on" INTEGER NOT NULL DEFAULT 1, confirmed TEXT NOT NULL DEFAULT '',
  value TEXT NOT NULL DEFAULT '{}', basis TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (project_id, rule)
);

-- What the person did about a finding. `stamp` is of the values the rule saw: when they change the finding is open again.
CREATE TABLE finding_notes (
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE, key TEXT NOT NULL,
  stamp TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', acted_on TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (project_id, key)
);

CREATE TABLE checklist (
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE, month TEXT NOT NULL, item TEXT NOT NULL,
  result TEXT NOT NULL DEFAULT '', action TEXT NOT NULL DEFAULT '', date TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (project_id, month, item)
);

-- Expenses the model thought worth a look.
CREATE TABLE looks (
  expense_id INTEGER PRIMARY KEY REFERENCES expenses (id) ON DELETE CASCADE,
  reason TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'open', at INTEGER NOT NULL
);

CREATE TABLE history (
  id INTEGER PRIMARY KEY, expense_id INTEGER NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  at INTEGER NOT NULL, who TEXT NOT NULL, what TEXT NOT NULL, field TEXT NOT NULL DEFAULT '',
  before TEXT NOT NULL DEFAULT '', after TEXT NOT NULL DEFAULT ''
);
CREATE INDEX history_of ON history (expense_id, id);

-- The table read for bulk entry, one a project, kept until it is saved or cleared.
CREATE TABLE imports (project_id INTEGER PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE, data TEXT NOT NULL);
