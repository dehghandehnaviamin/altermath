-- Fails at once if it cannot be built online.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
CREATE INDEX orders_code ON orders (code) ALGORITHM=INPLACE LOCK=NONE;
