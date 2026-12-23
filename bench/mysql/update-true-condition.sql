-- The condition holds for every row.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
UPDATE orders SET code = 'x' WHERE 1 = 1;
