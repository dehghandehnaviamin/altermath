-- The column is only added if it is missing.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
SET @found = (
    SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'orders' AND column_name = 'coupon'
);
SET @sql = IF(@found = 0, 'ALTER TABLE orders ADD COLUMN coupon VARCHAR(20)', 'SELECT 1');
PREPARE stmt FROM @sql;
EXECUTE stmt;
DEALLOCATE PREPARE stmt;
