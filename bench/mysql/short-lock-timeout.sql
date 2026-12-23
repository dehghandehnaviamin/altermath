-- An instant change that waits for a long query, but gives up after a second.
-- mysql: safe
-- mariadb: safe
-- blocker: yes

SET SESSION lock_wait_timeout = 1;
ALTER TABLE orders ADD COLUMN coupon VARCHAR(20);
