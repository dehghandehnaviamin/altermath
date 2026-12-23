-- Running code still reads the view.
-- mysql: breaks-queries
-- mariadb: breaks-queries

SET SESSION lock_wait_timeout = 5;
DROP VIEW IF EXISTS paid_orders;
