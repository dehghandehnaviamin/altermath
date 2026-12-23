-- One row is locked.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
UPDATE orders SET code = 'x' WHERE id = 5;
