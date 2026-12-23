-- The values of an ENUM change their order, which copies the table.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders MODIFY status ENUM('paid', 'new') NOT NULL DEFAULT 'new';
