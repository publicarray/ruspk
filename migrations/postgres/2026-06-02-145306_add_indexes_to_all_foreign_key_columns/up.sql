-- Add indexes to all foreign key columns
-- Same as spkrepo's migration 02a2b583dfae.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '05cba02585a2') THEN
    RETURN;
END IF;

CREATE INDEX idx_build_version_active ON build (version_id, active);
CREATE INDEX ix_build_firmware_max_id ON build (firmware_max_id);
CREATE INDEX ix_build_firmware_min_id ON build (firmware_min_id);
CREATE INDEX ix_build_publisher_user_id ON build (publisher_user_id);
CREATE INDEX ix_build_architecture_architecture_id ON build_architecture (architecture_id);
CREATE INDEX ix_build_architecture_build_id ON build_architecture (build_id);
CREATE INDEX ix_download_architecture_id ON download (architecture_id);
CREATE INDEX ix_download_build_id ON download (build_id);
CREATE INDEX ix_download_date ON download (date);
CREATE INDEX ix_package_author_user_id ON package (author_user_id);
CREATE INDEX ix_package_user_maintainer_package_id ON package_user_maintainer (package_id);
CREATE INDEX ix_package_user_maintainer_user_id ON package_user_maintainer (user_id);
CREATE INDEX ix_screenshot_package_id ON screenshot (package_id);
CREATE INDEX ix_user_role_role_id ON user_role (role_id);
CREATE INDEX ix_user_role_user_id ON user_role (user_id);
CREATE INDEX ix_version_service_dependency_service_id ON version_service_dependency (service_id);
CREATE INDEX ix_version_service_dependency_version_id ON version_service_dependency (version_id);

UPDATE alembic_version SET version_num = '02a2b583dfae';
END $ruspk$;
