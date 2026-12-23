-- Every row is written again in the new character set.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders CONVERT TO CHARACTER SET utf8mb4;
