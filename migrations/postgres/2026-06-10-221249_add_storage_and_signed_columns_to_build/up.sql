-- add storage and signed columns to build
-- Same as spkrepo's migration 3fdb8480a9f5.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'c63ff65c708a') THEN
    RETURN;
END IF;

IF NOT EXISTS (SELECT 1 FROM pg_type WHERE typname = 'storage_location') THEN CREATE TYPE storage_location AS ENUM ('local', 'remote'); END IF;
ALTER TABLE build ADD COLUMN storage storage_location DEFAULT 'local' NOT NULL;
ALTER TABLE build ADD COLUMN signed BOOLEAN DEFAULT 'false' NOT NULL;

UPDATE alembic_version SET version_num = '3fdb8480a9f5';
END $ruspk$;
