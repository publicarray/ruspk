-- add target firmware tracking to download stats
-- Same as spkrepo's migration 325d7d86f788.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '3fdb8480a9f5') THEN
    RETURN;
END IF;

ALTER TABLE download_stat ADD COLUMN target_firmware_build INTEGER;
ALTER TABLE download_stat ADD COLUMN target_noarch BOOLEAN DEFAULT false NOT NULL;
ALTER TABLE download_stat DROP CONSTRAINT uq_download_stat;
ALTER TABLE download_stat ADD CONSTRAINT uq_download_stat UNIQUE (package_id, architecture_id, firmware_build, target_firmware_build, date);
CREATE INDEX ix_download_stat_target_firmware_build ON download_stat (target_firmware_build);

UPDATE alembic_version SET version_num = '325d7d86f788';
END $ruspk$;
