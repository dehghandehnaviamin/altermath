-- A value at the end, with a guarantee that only the definition changes.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY status ENUM('new', 'paid', 'sent') NOT NULL DEFAULT 'new', ALGORITHM=INSTANT;
