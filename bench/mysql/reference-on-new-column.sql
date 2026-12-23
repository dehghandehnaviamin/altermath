-- MySQL ignores the reference, MariaDB adds a foreign key.
-- mysql: safe
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN seller_id BIGINT REFERENCES customers (id);
