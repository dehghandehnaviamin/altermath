-- The rows are numbered while writes wait.
-- mysql: blocks-writes
-- mariadb: blocks-writes
-- table: log_lines

SET SESSION lock_wait_timeout = 5;
ALTER TABLE log_lines ADD COLUMN line_no BIGINT NOT NULL AUTO_INCREMENT, ADD UNIQUE KEY log_lines_line_no (line_no);
