-- The value is calculated when it is read.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN total_cents BIGINT GENERATED ALWAYS AS (total * 100) VIRTUAL;
