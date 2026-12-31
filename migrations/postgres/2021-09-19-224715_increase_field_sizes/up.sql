-- Increase field sizes
-- Same as spkrepo's migration dc7687894ba7.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'd785f1fb2307') THEN
    RETURN;
END IF;

ALTER TABLE version ALTER COLUMN conf_dependencies TYPE TEXT;
ALTER TABLE version ALTER COLUMN conf_conflicts TYPE TEXT;
ALTER TABLE version ALTER COLUMN conf_privilege TYPE TEXT;
ALTER TABLE version ALTER COLUMN conf_resource TYPE TEXT;

UPDATE alembic_version SET version_num = 'dc7687894ba7';
END $ruspk$;
