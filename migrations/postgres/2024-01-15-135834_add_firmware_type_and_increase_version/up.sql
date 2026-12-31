-- Add firmware type and increase version length
-- Same as spkrepo's migration f95855ce9471.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '76d559b4e873') THEN
    RETURN;
END IF;

ALTER TABLE firmware ADD COLUMN type VARCHAR(4);

UPDATE firmware
        SET type = CASE
            WHEN version LIKE '1.%' THEN 'srm'
            ELSE 'dsm'
        END;
ALTER TABLE firmware ALTER COLUMN type SET NOT NULL;
ALTER TABLE firmware ALTER COLUMN version TYPE VARCHAR(4);

UPDATE alembic_version SET version_num = 'f95855ce9471';
END $ruspk$;
