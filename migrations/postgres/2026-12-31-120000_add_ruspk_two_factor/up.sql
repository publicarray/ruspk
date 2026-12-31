-- two-factor login
-- The only column that spkrepo does not have. It ignores it, and alembic_version stays the same.
ALTER TABLE "user" ADD COLUMN IF NOT EXISTS ruspk_two_factor TEXT;
