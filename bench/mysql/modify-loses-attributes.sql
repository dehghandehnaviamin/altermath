-- MODIFY without NOT NULL and DEFAULT removes both.
-- mysql: bad-rows
-- mariadb: bad-rows
-- check: UPDATE orders SET touched = NULL WHERE id = 1

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY touched INT;
