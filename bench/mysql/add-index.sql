-- Built while the table is in use.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD INDEX orders_code (code);
