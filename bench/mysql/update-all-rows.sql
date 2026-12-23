-- The rows stay locked until the whole statement is done.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
UPDATE orders SET code = 'x';
