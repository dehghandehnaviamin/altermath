-- MySQL copies the table, MariaDB changes only its definition.
-- mysql: blocks-writes
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN discount INT DEFAULT 0 CHECK (discount >= 0);
