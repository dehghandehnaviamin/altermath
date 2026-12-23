-- A value at the end only changes the definition.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY status ENUM('new', 'paid', 'sent') NOT NULL DEFAULT 'new';
