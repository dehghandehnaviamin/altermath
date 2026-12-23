-- The new partition is empty.
-- mysql: safe
-- mariadb: safe
-- table: events

SET SESSION lock_wait_timeout = 5;
ALTER TABLE events ADD PARTITION (PARTITION p3 VALUES LESS THAN (2000000));
