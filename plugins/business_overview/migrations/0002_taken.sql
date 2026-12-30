-- What came from another plugin: `list` is a group of `lines` or `receivables`, `row` the id there, if any. A line that is
-- not of this amount any more was changed by hand and counts as the person's own.
CREATE TABLE taken (
  month TEXT NOT NULL,
  list TEXT NOT NULL,
  key TEXT NOT NULL,
  plugin TEXT NOT NULL,
  row TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL,
  PRIMARY KEY (month, list, key)
) STRICT;
