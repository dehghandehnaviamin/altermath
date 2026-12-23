-- All rows are checked while writes wait.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD CONSTRAINT total_positive CHECK (total >= 0);
