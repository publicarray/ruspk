-- Remove unused extract_size column and add size column to build table
-- Same as spkrepo's migration 05cba02585a2.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '30bc0c0455f8') THEN
    RETURN;
END IF;

ALTER TABLE build ADD COLUMN size INTEGER;
ALTER TABLE build DROP COLUMN extract_size;

UPDATE alembic_version SET version_num = '05cba02585a2';
END $ruspk$;
