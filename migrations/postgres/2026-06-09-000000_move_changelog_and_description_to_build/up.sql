-- Move changelog and description from version to build
-- Same as spkrepo's migration c63ff65c708a.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '23bbd5c74cd0') THEN
    RETURN;
END IF;

ALTER TABLE build ADD COLUMN changelog TEXT;

CREATE TABLE build_description (
    build_id INTEGER NOT NULL,
    language_id INTEGER NOT NULL,
    description TEXT NOT NULL,
    PRIMARY KEY (build_id, language_id),
    FOREIGN KEY(build_id) REFERENCES build (id),
    FOREIGN KEY(language_id) REFERENCES language (id)
);

UPDATE build
        SET changelog = (
            SELECT changelog FROM version WHERE version.id = build.version_id
        );
INSERT INTO build_description (build_id, language_id, description)
        SELECT b.id, d.language_id, d.description
        FROM build b
        JOIN description d ON d.version_id = b.version_id;
ALTER TABLE version DROP COLUMN changelog;

DROP TABLE description;

UPDATE alembic_version SET version_num = 'c63ff65c708a';
END $ruspk$;
