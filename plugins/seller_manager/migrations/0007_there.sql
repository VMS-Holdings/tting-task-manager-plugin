-- What the store itself says of a product: on, off, out, soon, ended, banned, held, gone; '' is not known.
ALTER TABLE listings ADD COLUMN there TEXT NOT NULL DEFAULT '';
-- The options that were on sale when selling was stopped here, so that only those start again.
ALTER TABLE listings ADD COLUMN stopped TEXT NOT NULL DEFAULT '[]';
-- Options stopped before that: the seller may have stopped them again at the store, so starting them is asked first.
ALTER TABLE listings ADD COLUMN stopped_before TEXT NOT NULL DEFAULT '[]';
-- What the seller asked for here: hold (a new product must not be sold yet), stop (not done yet), off (done).
ALTER TABLE listings ADD COLUMN wish TEXT NOT NULL DEFAULT '';
-- The photo's address at the seller's own hosting, for stores that take photos only as addresses. `url` is the one at Naver.
ALTER TABLE photos ADD COLUMN public_url TEXT NOT NULL DEFAULT '';
