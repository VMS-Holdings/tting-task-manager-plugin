-- For `stock`, also the quantity and price that came: the amount alone does not tell a product that was changed by hand.
ALTER TABLE taken ADD COLUMN qty INTEGER;
ALTER TABLE taken ADD COLUMN price INTEGER;
