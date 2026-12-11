-- Safe migration: add nullable column with default
ALTER TABLE users ADD COLUMN last_login_at TIMESTAMP DEFAULT NOW();

-- Safe: create index concurrently
CREATE INDEX CONCURRENTLY idx_users_email ON users (email);
