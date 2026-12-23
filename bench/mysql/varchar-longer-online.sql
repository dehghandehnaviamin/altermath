-- A longer VARCHAR below 256 bytes, with a guarantee that writes continue.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY note VARCHAR(100), ALGORITHM=INPLACE, LOCK=NONE;
