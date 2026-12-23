-- FULLTEXT indexes are not built online.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD FULLTEXT INDEX orders_note (note);
