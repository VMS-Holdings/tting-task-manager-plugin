-- The list shows the newest first. Without this every look at it sorts all greetings.
CREATE INDEX greetings_newest ON greetings (at DESC, id DESC);
