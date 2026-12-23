-- COPY blocks writes for a change that needs no copy.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN coupon VARCHAR(20), ALGORITHM=COPY;
