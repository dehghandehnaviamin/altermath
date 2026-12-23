-- The table is copied and loses transactions.
-- mysql: blocks-writes
-- mariadb: blocks-writes

SET SESSION lock_wait_timeout = 5;
ALTER TABLE orders ENGINE=MyISAM;
