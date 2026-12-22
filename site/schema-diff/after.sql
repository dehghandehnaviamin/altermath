CREATE TABLE users (
    id BIGINT PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT
);
CREATE INDEX idx_users_email
    ON users (email);
