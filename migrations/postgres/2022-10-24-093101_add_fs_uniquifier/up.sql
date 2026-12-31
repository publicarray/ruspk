-- Add fs_uniquifier
-- Same as spkrepo's migration 76d559b4e873.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'd429595e8362') THEN
    RETURN;
END IF;

ALTER TABLE "user" ADD COLUMN fs_uniquifier VARCHAR(255) DEFAULT md5(random()::text) NOT NULL;
ALTER TABLE "user" ADD CONSTRAINT user_fs_uniquifier_key UNIQUE (fs_uniquifier);

UPDATE alembic_version SET version_num = '76d559b4e873';
END $ruspk$;
