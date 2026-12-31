-- Split Build Firmware and add Build Manifest
-- Same as spkrepo's migration 30bc0c0455f8.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = 'f95855ce9471') THEN
    RETURN;
END IF;

ALTER TABLE build ADD COLUMN firmware_min_id INTEGER;
ALTER TABLE build ADD COLUMN firmware_max_id INTEGER;
ALTER TABLE build ADD CONSTRAINT fk_build_firmware_min_id FOREIGN KEY (firmware_min_id) REFERENCES firmware (id);
ALTER TABLE build ADD CONSTRAINT fk_build_firmware_max_id FOREIGN KEY (firmware_max_id) REFERENCES firmware (id);
UPDATE build SET firmware_min_id = firmware_id;
ALTER TABLE build ALTER COLUMN firmware_min_id SET NOT NULL;
ALTER TABLE build DROP CONSTRAINT build_firmware_id_fkey;
ALTER TABLE build DROP COLUMN firmware_id;

CREATE TABLE buildmanifest (
    id SERIAL NOT NULL,
    build_id INTEGER NOT NULL,
    dependencies VARCHAR(255),
    conf_dependencies TEXT,
    conflicts VARCHAR(255),
    conf_conflicts TEXT,
    conf_privilege TEXT,
    conf_resource TEXT,
    PRIMARY KEY (id),
    UNIQUE (build_id),
    FOREIGN KEY (build_id) REFERENCES build (id)
);
INSERT INTO buildmanifest (build_id, dependencies, conf_dependencies, conflicts, conf_conflicts, conf_privilege, conf_resource)
SELECT b.id, v.dependencies, v.conf_dependencies, v.conflicts, v.conf_conflicts, v.conf_privilege, v.conf_resource
FROM build b JOIN version v ON v.id = b.version_id;
ALTER TABLE version DROP COLUMN conf_resource;
ALTER TABLE version DROP COLUMN conf_dependencies;
ALTER TABLE version DROP COLUMN conf_conflicts;
ALTER TABLE version DROP COLUMN dependencies;
ALTER TABLE version DROP COLUMN conf_privilege;
ALTER TABLE version DROP COLUMN conflicts;

UPDATE alembic_version SET version_num = '30bc0c0455f8';
END $ruspk$;
