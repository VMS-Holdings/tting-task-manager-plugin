-- What buyers choose by and what they are asked to write, for each product at Naver that was ordered. Told apart, orders of one product share its cost.
CREATE TABLE asked (
  store_id INTEGER NOT NULL REFERENCES stores(id) ON DELETE CASCADE,
  market_no TEXT NOT NULL,
  body TEXT NOT NULL,
  read_at INTEGER NOT NULL,
  PRIMARY KEY (store_id, market_no)
);
