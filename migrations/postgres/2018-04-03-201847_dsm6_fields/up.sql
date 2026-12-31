-- Update for DSM6, screenshot path adjusted for longer package names
-- Same as spkrepo's migration d785f1fb2307.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '26b4c36c11e') THEN
    RETURN;
END IF;

ALTER TABLE screenshot ALTER COLUMN path TYPE VARCHAR(200);
ALTER TABLE version ADD COLUMN conf_privilege VARCHAR(255);
ALTER TABLE version ADD COLUMN conf_resource VARCHAR(255);

UPDATE alembic_version SET version_num = 'd785f1fb2307';
END $ruspk$;
