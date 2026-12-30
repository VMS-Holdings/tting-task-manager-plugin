-- What was done with a row another plugin offered. It counts as entered while the entry is there: an entry that is
-- deleted offers its row again, and one that is put back takes it again, so `entry_id` stays.
CREATE TABLE offers (
  plugin TEXT NOT NULL,
  row TEXT NOT NULL,
  entry_id INTEGER,
  -- `done`: not offered any more. `apart`: not the entry it looks like.
  mark TEXT CHECK (mark IN ('done', 'apart')),
  PRIMARY KEY (plugin, row)
) STRICT;
