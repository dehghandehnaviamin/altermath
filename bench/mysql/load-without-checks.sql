-- Orphans get in, and nothing finds them later.
-- mysql: bad-rows
-- mariadb: bad-rows
-- check: SELECT COUNT(*) FROM addresses a LEFT JOIN customers c ON c.id = a.customer_id WHERE c.id IS NULL

SET SESSION lock_wait_timeout = 5;
SET FOREIGN_KEY_CHECKS = 0;
INSERT INTO addresses (customer_id, city) VALUES (999999999, 'Nowhere');
SET FOREIGN_KEY_CHECKS = 1;
