-- The rows of the partition are gone.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
ALTER TABLE events TRUNCATE PARTITION p0;
