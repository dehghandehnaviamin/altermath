-- A shorter VARCHAR copies the table and fails on longer values.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY note VARCHAR(40);
