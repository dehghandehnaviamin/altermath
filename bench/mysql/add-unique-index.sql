-- Built while the table is in use. It fails if there are duplicates.
-- mysql: safe
-- mariadb: safe
-- table: log_lines

SET SESSION lock_wait_timeout = 5;
ALTER TABLE log_lines ADD UNIQUE KEY log_lines_ref (ref);
