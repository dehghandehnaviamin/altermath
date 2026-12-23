-- Every row gets its own value. MySQL refuses the statement if it writes a binary log.
-- mysql: fails
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN public_id CHAR(36) NOT NULL DEFAULT (UUID());
