-- A cheap change is copied together with an expensive one.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders
    ADD COLUMN coupon VARCHAR(20),
    MODIFY total DECIMAL(14, 2) NOT NULL DEFAULT 0;
