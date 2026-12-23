-- The rows of the partition move while writes wait.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- table: events
-- rows: 900000

SET SESSION lock_wait_timeout = 5;
ALTER TABLE events REORGANIZE PARTITION p2 INTO (
    PARTITION p2a VALUES LESS THAN (600000),
    PARTITION p2b VALUES LESS THAN (1000000)
);
