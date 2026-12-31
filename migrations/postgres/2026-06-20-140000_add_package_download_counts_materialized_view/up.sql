-- add package_download_counts materialized view, firmware/architecture indexes
-- Same as spkrepo's migration 3f5664905242.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '1fa3599ed198') THEN
    RETURN;
END IF;

CREATE MATERIALIZED VIEW package_download_counts AS
            SELECT
                package_id,
                COALESCE(SUM(count), 0) AS download_count,
                COALESCE(
                    SUM(count) FILTER (WHERE date >= CURRENT_DATE - 90), 0
                ) AS recent_download_count
            FROM download_stat
            GROUP BY package_id
            WITH DATA;

CREATE UNIQUE INDEX ix_package_download_counts_package_id ON package_download_counts (package_id);
CREATE INDEX ix_firmware_version ON firmware (version text_pattern_ops);
CREATE INDEX ix_firmware_build_version ON firmware (build, version text_pattern_ops);
CREATE INDEX ix_architecture_id_code ON architecture (id, code);

UPDATE alembic_version SET version_num = '3f5664905242';
END $ruspk$;
