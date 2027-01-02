-- Since when the store's first keys wait for Coupang to turn them on. NULL: they worked, or were not new.
ALTER TABLE stores ADD COLUMN waits_since INTEGER;
