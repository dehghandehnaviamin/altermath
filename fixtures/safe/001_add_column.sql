-- Safe: give up instead of waiting for a long query
SET lock_timeout = '5s';

-- Safe: add nullable column with default
ALTER TABLE users ADD COLUMN last_login_at TIMESTAMP DEFAULT NOW();

-- Safe: create index concurrently
CREATE INDEX CONCURRENTLY idx_users_email ON users (email);
