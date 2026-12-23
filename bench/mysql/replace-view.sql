-- The view keeps its name and columns.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
CREATE OR REPLACE VIEW paid_orders AS
    SELECT id, customer_id, total FROM orders WHERE status = 'paid' AND total > 0;
