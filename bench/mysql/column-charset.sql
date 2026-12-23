-- A new character set for one column writes every row again.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY note VARCHAR(50) CHARACTER SET utf8mb4;
