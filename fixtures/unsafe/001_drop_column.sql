-- UNSAFE: drops a column with user data
ALTER TABLE users DROP COLUMN email;

-- UNSAFE: non-concurrent index on large table
CREATE INDEX idx_users_name ON users (name);
