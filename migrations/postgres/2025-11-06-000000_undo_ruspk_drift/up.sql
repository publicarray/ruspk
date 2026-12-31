-- Undo ruspk's own changes to spkrepo's schema (a renamed column, extra indexes,
-- constraint names), without which the migrations that follow would fail, and what
-- dumps from old PostgreSQL versions lack: a primary key and integer sequences.
DO $ruspk$
DECLARE
    name text;
BEGIN
IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'alembic_version'::regclass AND contype = 'p') THEN
    ALTER TABLE alembic_version ADD CONSTRAINT alembic_version_pkc PRIMARY KEY (version_num);
END IF;
FOREACH name IN ARRAY ARRAY['min', 'max'] LOOP
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'build'::regclass
               AND conname = format('build_firmware_%s_id_fkey', name)) THEN
        EXECUTE format('ALTER TABLE build RENAME CONSTRAINT build_firmware_%1$s_id_fkey TO fk_build_firmware_%1$s_id', name);
    END IF;
END LOOP;
FOR name IN SELECT sequencename FROM pg_sequences
            WHERE schemaname = current_schema() AND data_type = 'bigint'::regtype LOOP
    EXECUTE format('ALTER SEQUENCE %I AS integer', name);
END LOOP;

-- later revisions have these indexes and this column themselves
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '30bc0c0455f8') THEN
    RETURN;
END IF;
IF NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema()
               AND table_name = 'build' AND column_name = 'extract_size') THEN
    ALTER TABLE build RENAME COLUMN size TO extract_size;
END IF;
DROP INDEX IF EXISTS
    idx_build_version_active, idx_download_build_id, idx_download_build_id_date,
    ix_build_architecture_architecture_id, ix_build_architecture_build_id,
    ix_build_firmware_max_id, ix_build_firmware_min_id, ix_build_publisher_user_id,
    ix_download_architecture_id, ix_download_date, ix_package_author_user_id, ix_screenshot_package_id,
    ix_version_service_dependency_service_id, ix_version_service_dependency_version_id;
END $ruspk$;
