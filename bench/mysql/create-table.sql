-- Nobody uses the table yet.
-- mysql: safe
-- mariadb: safe

SET SESSION lock_wait_timeout = 5;
CREATE TABLE refunds (
    id BIGINT PRIMARY KEY AUTO_INCREMENT,
    order_id BIGINT NOT NULL,
    amount DECIMAL(10, 2) NOT NULL CHECK (amount > 0),
    CONSTRAINT refunds_order FOREIGN KEY (order_id) REFERENCES orders (id)
);
CREATE INDEX refunds_amount ON refunds (amount);
ALTER TABLE refunds MODIFY amount DECIMAL(12, 2) NOT NULL;
