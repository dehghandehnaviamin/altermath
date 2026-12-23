-- The rows move back to one table.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- table: events

SET SESSION lock_wait_timeout = 5;
ALTER TABLE events REMOVE PARTITIONING;
