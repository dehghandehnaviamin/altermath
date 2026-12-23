-- Duplicates are accepted from now on.
-- mysql: bad-rows
-- mariadb: bad-rows
-- check: INSERT INTO customers (email) VALUES ('1@example.com')

SET SESSION lock_wait_timeout = 5;
ALTER TABLE customers DROP INDEX customers_email;
