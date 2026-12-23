-- Orphans are accepted from now on.
-- mysql: bad-rows
-- mariadb: bad-rows
-- check: INSERT INTO addresses (customer_id, city) VALUES (999999999, 'Nowhere')

SET SESSION lock_wait_timeout = 5;
ALTER TABLE addresses DROP FOREIGN KEY addresses_customer;
