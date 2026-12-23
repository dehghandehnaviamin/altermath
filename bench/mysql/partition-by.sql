-- The rows move to the new partitions.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- table: log_lines

SET SESSION lock_wait_timeout = 5;
ALTER TABLE log_lines PARTITION BY HASH (id) PARTITIONS 4;
