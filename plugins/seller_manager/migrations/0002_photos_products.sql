-- The picture itself is photos/<id>.<ext> in the data folder. `url`: Naver's copy.
CREATE TABLE photos (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ext TEXT NOT NULL,
  w INTEGER NOT NULL,
  h INTEGER NOT NULL,
  thumb TEXT NOT NULL,
  url TEXT NOT NULL DEFAULT '',
  made_at INTEGER NOT NULL
);

-- `body` is what the seller wrote, as one JSON document.
CREATE TABLE products (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '{}',
  made_at INTEGER NOT NULL,
  changed_at INTEGER NOT NULL
);

-- A product at one store. `market_no` is the number later calls need, `shop_no` the one in the address of its page.
CREATE TABLE listings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  product_id INTEGER NOT NULL REFERENCES products (id) ON DELETE CASCADE,
  store_id INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('sending', 'ok', 'wait', 'bad', 'unsure')),
  market_no TEXT NOT NULL DEFAULT '',
  shop_no TEXT NOT NULL DEFAULT '',
  words TEXT NOT NULL DEFAULT '',
  sent_at INTEGER NOT NULL,
  checked_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (product_id, store_id)
);

-- The marketplaces' own lists, read again now and then.
CREATE TABLE categories (
  market TEXT NOT NULL,
  id TEXT NOT NULL,
  path TEXT NOT NULL,
  PRIMARY KEY (market, id)
);
