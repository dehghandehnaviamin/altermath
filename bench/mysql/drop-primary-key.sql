-- The table is copied, and duplicates are possible afterwards.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- table: log_lines

SET SESSION lock_wait_timeout = 5;
ALTER TABLE log_lines DROP PRIMARY KEY;
