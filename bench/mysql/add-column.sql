-- Only the definition changes.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN coupon VARCHAR(20);
