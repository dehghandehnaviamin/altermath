-- ALTER TABLE commits the INSERT before it, so ROLLBACK undoes nothing.
-- mysql: not-atomic
-- mariadb: not-atomic
-- check: SELECT COUNT(*) FROM addresses

SET SESSION lock_wait_timeout = 5;
START TRANSACTION;
INSERT INTO addresses (customer_id, city) VALUES (1, 'Berlin');
ALTER TABLE addresses ADD COLUMN zip VARCHAR(10);
COMMIT;
