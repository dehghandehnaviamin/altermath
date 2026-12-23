-- A longer VARCHAR below 256 bytes only changes the definition.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY note VARCHAR(100);
