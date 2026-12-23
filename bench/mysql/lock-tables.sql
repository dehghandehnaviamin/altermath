-- Nothing else can use the table until UNLOCK TABLES.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
LOCK TABLES orders WRITE;
UPDATE orders SET code = 'x' WHERE code IS NULL OR code <> 'x';
UNLOCK TABLES;
