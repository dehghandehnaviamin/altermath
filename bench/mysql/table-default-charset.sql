-- New columns use it, existing ones stay as they are.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders DEFAULT CHARACTER SET utf8mb4;
