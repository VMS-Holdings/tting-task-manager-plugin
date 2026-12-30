-- The number whose press set the mine off, since one of the flags around it was wrong. NULL when the mine itself was opened.
ALTER TABLE games ADD COLUMN lost_by INTEGER;
