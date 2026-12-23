-- Inserts that do not know the new column fail.
-- mysql: breaks-queries
-- mariadb: breaks-queries

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ADD COLUMN channel INT NOT NULL DEFAULT 1;
ALTER TABLE orders ALTER COLUMN channel DROP DEFAULT;
