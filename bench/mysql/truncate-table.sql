-- The rows are gone.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
TRUNCATE TABLE log_lines;
