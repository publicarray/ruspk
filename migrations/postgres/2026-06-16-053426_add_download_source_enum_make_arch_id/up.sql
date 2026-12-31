-- add download_source enum, make arch_id and fw_build nullable
-- Same as spkrepo's migration 1fa3599ed198.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '325d7d86f788') THEN
    RETURN;
END IF;

IF NOT EXISTS (SELECT 1 FROM pg_type WHERE typname = 'download_source') THEN CREATE TYPE download_source AS ENUM ('catalog', 'manual'); END IF;
ALTER TABLE download_stat ADD COLUMN download_source download_source DEFAULT 'catalog' NOT NULL;
ALTER TABLE download_stat ALTER COLUMN architecture_id DROP NOT NULL;
ALTER TABLE download_stat ALTER COLUMN firmware_build DROP NOT NULL;

UPDATE alembic_version SET version_num = '1fa3599ed198';
END $ruspk$;
