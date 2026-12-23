-- FULLTEXT indexes are not built online, also with CREATE INDEX.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
CREATE FULLTEXT INDEX orders_note ON orders (note);
