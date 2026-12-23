-- A condition that holds for most rows locks them just as long.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
UPDATE orders SET code = 'x' WHERE code IS NULL OR code <> 'x';
