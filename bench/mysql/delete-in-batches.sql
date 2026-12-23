-- Each statement locks few rows.
-- mysql: safe
-- mariadb: safe
-- table: orders

SET SESSION lock_wait_timeout = 5;
DELETE FROM log_lines WHERE ref < 1000 LIMIT 500;
DELETE FROM log_lines WHERE ref < 1000 LIMIT 500;
