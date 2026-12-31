-- move wizard and startable flags to build
-- Same as spkrepo's migration 122f1470036c.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'a31d062ef2ac') THEN
    RETURN;
END IF;

ALTER TABLE build ADD COLUMN install_wizard BOOLEAN;
ALTER TABLE build ADD COLUMN upgrade_wizard BOOLEAN;
ALTER TABLE build ADD COLUMN startable BOOLEAN;

UPDATE build
        SET install_wizard = (
                SELECT version.install_wizard FROM version
                WHERE version.id = build.version_id
            ),
            upgrade_wizard = (
                SELECT version.upgrade_wizard FROM version
                WHERE version.id = build.version_id
            ),
            startable = (
                SELECT version.startable FROM version
                WHERE version.id = build.version_id
            );
ALTER TABLE version DROP COLUMN install_wizard;
ALTER TABLE version DROP COLUMN upgrade_wizard;
ALTER TABLE version DROP COLUMN startable;

UPDATE alembic_version SET version_num = '122f1470036c';
END $ruspk$;
