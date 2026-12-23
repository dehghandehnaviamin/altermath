-- INT becomes BIGINT, which copies the table.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY touched BIGINT NOT NULL DEFAULT 0;
