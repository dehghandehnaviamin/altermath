-- CHANGE with a new name: running code still uses the old one.
-- mysql: breaks-queries
-- mariadb: breaks-queries

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders CHANGE note remark VARCHAR(50);
