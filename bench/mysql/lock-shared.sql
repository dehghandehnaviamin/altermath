-- LOCK=SHARED blocks writes while an index is built that needs no lock.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- rows: 900000

SET SESSION lock_wait_timeout = 5;
CREATE INDEX orders_code ON orders (code) LOCK=SHARED;
