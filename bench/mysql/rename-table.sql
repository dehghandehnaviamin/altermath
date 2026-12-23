-- Running code still uses the old name.
-- mysql: breaks-queries
-- mariadb: breaks-queries

SET SESSION lock_wait_timeout = 5;
RENAME TABLE orders TO purchases;
