-- IGNORE deletes rows with the same value. MySQL has removed the clause.
-- mysql: fails
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
ALTER IGNORE TABLE orders ADD UNIQUE KEY orders_customer_once (customer_id);
