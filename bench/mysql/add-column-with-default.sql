-- The default is kept in the definition.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN channel INT NOT NULL DEFAULT 1 AFTER status;
