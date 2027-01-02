-- Ads and the WING ID belong to a store. What was kept for a marketplace is copied to its store, and stays where it was for an older version.
ALTER TABLE left_stores ADD COLUMN name TEXT NOT NULL DEFAULT '';

CREATE TABLE store_ads (
  store_id INTEGER NOT NULL,
  day TEXT NOT NULL,
  amount INTEGER NOT NULL,
  PRIMARY KEY (store_id, day)
);
INSERT INTO store_ads (store_id, day, amount)
SELECT id, day, amount FROM (
  SELECT coalesce((SELECT min(id) FROM stores s WHERE s.market = a.market), (SELECT min(id) FROM left_stores l WHERE l.market = a.market)) AS id, a.day, a.amount FROM ads a
) WHERE id IS NOT NULL;

INSERT INTO settings (key, value)
SELECT 'ads.daily.' || (SELECT min(id) FROM stores WHERE market = 'naver'), value FROM settings
WHERE key = 'ads.naver_daily' AND EXISTS (SELECT 1 FROM stores WHERE market = 'naver');

-- With Naver disconnected the daily amount ends today, day by day.
WITH RECURSIVE days (day, amount) AS (
  SELECT json_extract(value, '$.from'), json_extract(value, '$.amount') FROM settings WHERE key = 'ads.naver_daily' AND json_valid(value)
  UNION ALL
  SELECT date(day, '+1 day'), amount FROM days WHERE day < date('now', 'localtime')
)
INSERT OR IGNORE INTO store_ads (store_id, day, amount)
SELECT (SELECT min(id) FROM left_stores WHERE market = 'naver'), day, amount FROM days
WHERE day <> '' AND day <= date('now', 'localtime') AND amount > 0
  AND NOT EXISTS (SELECT 1 FROM stores WHERE market = 'naver') AND EXISTS (SELECT 1 FROM left_stores WHERE market = 'naver');

-- With two Coupang stores nobody knows whose ID it was, so it is asked again.
UPDATE settings SET value = json_set(value, '$.wing_ids', json_object(CAST(one.id AS TEXT), json_extract(value, '$.wing_id')))
FROM (
  SELECT CASE (SELECT count(*) FROM stores WHERE market = 'coupang')
    WHEN 1 THEN (SELECT id FROM stores WHERE market = 'coupang')
    WHEN 0 THEN (SELECT min(id) FROM left_stores WHERE market = 'coupang' HAVING count(*) = 1)
  END AS id
) one
WHERE key = 'seller' AND coalesce(CASE WHEN json_valid(value) THEN json_extract(value, '$.wing_id') END, '') <> '' AND one.id IS NOT NULL;

-- Stores of one marketplace with the same name cannot be told apart. Numbers start after the ones already in use.
UPDATE stores SET name = d.name || ' ' || (d.n - 1 + d.used)
FROM (
  SELECT id, name, row_number() OVER (PARTITION BY market, name ORDER BY id) AS n,
    max(1, coalesce((SELECT max(CAST(substr(o.name, length(s.name) + 2) AS INTEGER)) FROM stores o WHERE o.market = s.market AND substr(o.name, 1, length(s.name) + 1) = s.name || ' '), 1)) AS used
  FROM stores s
) d
WHERE d.id = stores.id AND d.n > 1;
