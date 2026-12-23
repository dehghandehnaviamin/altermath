-- The change is instant, but it waits for a long query, and all other queries wait behind it.
-- mysql: queue
-- mariadb: queue
-- blocker: yes

ALTER TABLE orders ADD COLUMN coupon VARCHAR(20);
