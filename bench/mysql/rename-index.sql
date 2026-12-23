-- Only the name of the index changes.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders RENAME INDEX orders_customer_id TO orders_by_customer;
