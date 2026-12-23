-- The rows are gone.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
DROP TABLE IF EXISTS log_lines;
