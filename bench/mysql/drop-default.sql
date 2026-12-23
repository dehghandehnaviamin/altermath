-- Inserts that rely on the default fail.
-- mysql: breaks-queries
-- mariadb: breaks-queries

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ALTER COLUMN touched DROP DEFAULT;
