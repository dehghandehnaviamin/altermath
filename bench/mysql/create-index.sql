-- Built while the table is in use.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
CREATE INDEX orders_code ON orders (code);
