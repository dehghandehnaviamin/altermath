-- The first step to remove an index.
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ALTER INDEX orders_customer_id IGNORED;
