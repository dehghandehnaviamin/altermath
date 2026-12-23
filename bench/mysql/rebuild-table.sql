-- InnoDB rebuilds the table in place.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ENGINE=InnoDB;
