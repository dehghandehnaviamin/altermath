-- The rows of the partition move to another table.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
CREATE TABLE events_old LIKE events;
ALTER TABLE events_old REMOVE PARTITIONING;
ALTER TABLE events EXCHANGE PARTITION p0 WITH TABLE events_old;
