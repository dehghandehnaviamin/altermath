-- Rows for a new feature.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
START TRANSACTION;
INSERT INTO customers (email) VALUES ('support@example.com'), ('billing@example.com');
COMMIT;
