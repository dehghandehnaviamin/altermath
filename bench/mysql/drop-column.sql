-- The values are gone.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders DROP COLUMN note;
