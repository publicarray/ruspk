-- Replace download with download_stat
-- Same as spkrepo's migration 23bbd5c74cd0.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '02a2b583dfae') THEN
    RETURN;
END IF;

CREATE TABLE download_stat (
    id SERIAL NOT NULL,
    package_id INTEGER NOT NULL,
    build_id INTEGER,
    architecture_id INTEGER NOT NULL,
    firmware_build INTEGER NOT NULL,
    date DATE NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(architecture_id) REFERENCES architecture (id),
    FOREIGN KEY(build_id) REFERENCES build (id) ON DELETE SET NULL,
    FOREIGN KEY(package_id) REFERENCES package (id),
    CONSTRAINT uq_download_stat UNIQUE (package_id, architecture_id, firmware_build, date)
);
CREATE INDEX ix_download_stat_architecture_id ON download_stat (architecture_id);
CREATE INDEX ix_download_stat_build_id ON download_stat (build_id);
CREATE INDEX ix_download_stat_date ON download_stat (date);
CREATE INDEX ix_download_stat_firmware_build ON download_stat (firmware_build);
CREATE INDEX ix_download_stat_package_id ON download_stat (package_id);
CREATE INDEX ix_download_stat_package_id_date ON download_stat (package_id, date);
DROP INDEX ix_download_architecture_id;
DROP INDEX ix_download_build_id;
DROP INDEX ix_download_date;

DROP TABLE download;
CREATE INDEX ix_version_package_id ON version (package_id);

UPDATE alembic_version SET version_num = '23bbd5c74cd0';
END $ruspk$;
