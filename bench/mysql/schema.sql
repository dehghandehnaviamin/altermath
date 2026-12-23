-- The tables that the migrations change. verify.py fills them with rows.

CREATE TABLE customers (
    id BIGINT PRIMARY KEY AUTO_INCREMENT,
    email VARCHAR(100) NOT NULL,
    UNIQUE KEY customers_email (email)
);

CREATE TABLE addresses (
    id BIGINT PRIMARY KEY AUTO_INCREMENT,
    customer_id BIGINT NOT NULL,
    city VARCHAR(50) NOT NULL,
    CONSTRAINT addresses_customer FOREIGN KEY (customer_id) REFERENCES customers (id)
);

CREATE TABLE orders (
    id BIGINT PRIMARY KEY AUTO_INCREMENT,
    customer_id BIGINT NOT NULL,
    status ENUM('new', 'paid') NOT NULL DEFAULT 'new',
    total DECIMAL(10, 2) NOT NULL DEFAULT 0,
    note VARCHAR(50),
    code CHAR(8) DEFAULT 'a',
    touched INT NOT NULL DEFAULT 0,
    KEY orders_customer_id (customer_id)
) DEFAULT CHARACTER SET latin1;

CREATE TABLE log_lines (
    id BIGINT NOT NULL PRIMARY KEY,
    ref BIGINT NOT NULL,
    message VARCHAR(100),
    touched INT NOT NULL DEFAULT 0
);

CREATE TABLE events (
    id BIGINT NOT NULL PRIMARY KEY,
    message VARCHAR(100),
    touched INT NOT NULL DEFAULT 0
)
PARTITION BY RANGE (id) (
    PARTITION p0 VALUES LESS THAN (200000),
    PARTITION p1 VALUES LESS THAN (400000),
    PARTITION p2 VALUES LESS THAN (1000000)
);

CREATE VIEW paid_orders AS
    SELECT id, customer_id, total FROM orders WHERE status = 'paid';
