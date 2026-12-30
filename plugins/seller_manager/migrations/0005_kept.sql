-- A store that was disconnected, by its account: connected again, it gets its old number and with it its orders and listings.
CREATE TABLE left_stores (
  market TEXT NOT NULL,
  account TEXT NOT NULL,
  id INTEGER NOT NULL,
  turn INTEGER NOT NULL,
  PRIMARY KEY (market, account)
);

-- The prices and counts last sent, by option name; '' is the product itself.
ALTER TABLE listings ADD COLUMN sent TEXT NOT NULL DEFAULT '{}';
