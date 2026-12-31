-- update build path length
-- Same as spkrepo's migration d429595e8362.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'dc7687894ba7') THEN
    RETURN;
END IF;

ALTER TABLE build ALTER COLUMN path TYPE VARCHAR(2048);

UPDATE alembic_version SET version_num = 'd429595e8362';
END $ruspk$;
