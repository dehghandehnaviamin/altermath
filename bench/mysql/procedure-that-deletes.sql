-- The DELETE is inside a procedure.
-- mysql: data-loss
-- mariadb: data-loss

SET SESSION lock_wait_timeout = 5;
DROP PROCEDURE IF EXISTS cleanup;
DELIMITER //
CREATE PROCEDURE cleanup()
BEGIN
    DELETE FROM log_lines;
END //
DELIMITER ;
CALL cleanup();
DROP PROCEDURE cleanup;
