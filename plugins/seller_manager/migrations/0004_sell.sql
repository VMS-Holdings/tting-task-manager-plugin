-- One line of an order. `market_key` is the marketplace's own number for the line.
CREATE TABLE orders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  store_id INTEGER NOT NULL,
  market TEXT NOT NULL,
  market_key TEXT NOT NULL,
  order_no TEXT NOT NULL,
  box_no TEXT NOT NULL DEFAULT '',
  item_no TEXT NOT NULL DEFAULT '',
  goods_id INTEGER,
  name TEXT NOT NULL,
  option TEXT NOT NULL DEFAULT '',
  qty INTEGER NOT NULL,
  amount INTEGER NOT NULL,
  ship_paid INTEGER NOT NULL DEFAULT 0,
  fee INTEGER,
  state TEXT NOT NULL CHECK (state IN ('new', 'wait', 'sent', 'done', 'gone')),
  day TEXT NOT NULL,
  -- The buyer asked to cancel or return it.
  claim INTEGER NOT NULL DEFAULT 0,
  receiver TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  zip TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  carrier TEXT NOT NULL DEFAULT '',
  tracking TEXT NOT NULL DEFAULT '',
  seen_at INTEGER NOT NULL,
  UNIQUE (store_id, market_key)
);
CREATE INDEX orders_day ON orders (day);

-- What the seller pays for a thing they sell, and to whom.
CREATE TABLE goods (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  store_id INTEGER NOT NULL,
  market_no TEXT NOT NULL,
  option TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL,
  supplier TEXT NOT NULL DEFAULT '',
  cost INTEGER,
  ship_cost INTEGER,
  UNIQUE (store_id, market_no, option)
);

-- Tracking numbers read from a file or pasted, until they are sent.
CREATE TABLE parcels (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  order_id INTEGER NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
  carrier TEXT NOT NULL,
  tracking TEXT NOT NULL,
  words TEXT NOT NULL DEFAULT '',
  -- The seller said: it left in two boxes; it leaves before the rest of its bundle.
  both INTEGER NOT NULL DEFAULT 0,
  alone INTEGER NOT NULL DEFAULT 0,
  UNIQUE (order_id, tracking)
);

CREATE TABLE ads (
  market TEXT NOT NULL,
  day TEXT NOT NULL,
  amount INTEGER NOT NULL,
  PRIMARY KEY (market, day)
);
