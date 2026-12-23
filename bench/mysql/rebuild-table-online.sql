-- Rebuilt in place with a guarantee that writes continue.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders FORCE, ALGORITHM=INPLACE, LOCK=NONE;
