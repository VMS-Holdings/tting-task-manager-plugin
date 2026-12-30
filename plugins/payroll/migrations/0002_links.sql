-- Who an employee is in another plugin, once the person said so. `name`: what they were called there then. Another name
-- under the same id is asked about again.
CREATE TABLE links (
  plugin TEXT NOT NULL,
  theirs TEXT NOT NULL,
  name TEXT NOT NULL,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  PRIMARY KEY (plugin, theirs),
  UNIQUE (plugin, staff)
) STRICT;
