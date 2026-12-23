-- The length needs a second byte. MariaDB can do this without a copy.
-- mysql: blocks-writes
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY note VARCHAR(300);
