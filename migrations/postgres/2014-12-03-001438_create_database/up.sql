-- Create database
-- Same as spkrepo's migration 26b4c36c11e.
-- Only for new databases. The unused tables of ruspk's own first schema are replaced.
DO $ruspk$
BEGIN
IF to_regclass('alembic_version') IS NOT NULL THEN
    RETURN;
END IF;
IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema()
           AND table_name = 'version_service_dependency' AND column_name = 'package_id') THEN
    IF EXISTS (SELECT 1 FROM "user") OR EXISTS (SELECT 1 FROM package) THEN
        RAISE EXCEPTION 'This database has the schema of ruspk from 2020 and contains data, which cannot be converted. Use a new database.';
    END IF;
    DROP TABLE version_service_dependency, user_role, package_user_maintainer, build_architecture, description, displayname, icon, download, screenshot, build, version, package, "user", role, architecture, language, firmware, service;
END IF;

CREATE TABLE alembic_version (
    version_num VARCHAR(32) NOT NULL,
    CONSTRAINT alembic_version_pkc PRIMARY KEY (version_num)
);

CREATE TABLE "user" (
    id SERIAL NOT NULL,
    username VARCHAR(50) NOT NULL,
    email VARCHAR(254) NOT NULL,
    password VARCHAR(255) NOT NULL,
    api_key VARCHAR(64),
    github_access_token VARCHAR(255),
    active BOOLEAN NOT NULL,
    confirmed_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    UNIQUE (api_key),
    UNIQUE (email),
    UNIQUE (username)
);

CREATE TABLE role (
    id SERIAL NOT NULL,
    name VARCHAR(50) NOT NULL,
    description VARCHAR(255),
    PRIMARY KEY (id),
    UNIQUE (name)
);
INSERT INTO role (name, description) VALUES ('admin', 'Administrator');
INSERT INTO role (name, description) VALUES ('package_admin', 'Package Administrator');
INSERT INTO role (name, description) VALUES ('developer', 'Developer');

CREATE TABLE architecture (
    id SERIAL NOT NULL,
    code VARCHAR(20) NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (code)
);
INSERT INTO architecture (code) VALUES ('noarch');
INSERT INTO architecture (code) VALUES ('ppc824x');
INSERT INTO architecture (code) VALUES ('ppc854x');
INSERT INTO architecture (code) VALUES ('ppc853x');
INSERT INTO architecture (code) VALUES ('88f628x');
INSERT INTO architecture (code) VALUES ('x86');
INSERT INTO architecture (code) VALUES ('bromolow');
INSERT INTO architecture (code) VALUES ('cedarview');
INSERT INTO architecture (code) VALUES ('qoriq');
INSERT INTO architecture (code) VALUES ('armada370');
INSERT INTO architecture (code) VALUES ('armadaxp');
INSERT INTO architecture (code) VALUES ('evansport');
INSERT INTO architecture (code) VALUES ('comcerto2k');
INSERT INTO architecture (code) VALUES ('avoton');
INSERT INTO architecture (code) VALUES ('armada375');

CREATE TABLE language (
    id SERIAL NOT NULL,
    code VARCHAR(3) NOT NULL,
    name VARCHAR(50),
    PRIMARY KEY (id),
    UNIQUE (code)
);
INSERT INTO language (code, name) VALUES ('enu', 'English');
INSERT INTO language (code, name) VALUES ('cht', 'Traditional Chinese');
INSERT INTO language (code, name) VALUES ('chs', 'Simplified Chinese');
INSERT INTO language (code, name) VALUES ('krn', 'Korean');
INSERT INTO language (code, name) VALUES ('ger', 'German');
INSERT INTO language (code, name) VALUES ('fre', 'French');
INSERT INTO language (code, name) VALUES ('ita', 'Italian');
INSERT INTO language (code, name) VALUES ('spn', 'Spanish');
INSERT INTO language (code, name) VALUES ('jpn', 'Japanese');
INSERT INTO language (code, name) VALUES ('dan', 'Danish');
INSERT INTO language (code, name) VALUES ('nor', 'Norwegian');
INSERT INTO language (code, name) VALUES ('sve', 'Swedish');
INSERT INTO language (code, name) VALUES ('nld', 'Dutch');
INSERT INTO language (code, name) VALUES ('rus', 'Russian');
INSERT INTO language (code, name) VALUES ('plk', 'Polish');
INSERT INTO language (code, name) VALUES ('ptb', 'Brazilian Portuguese');
INSERT INTO language (code, name) VALUES ('ptg', 'European Portuguese');
INSERT INTO language (code, name) VALUES ('hun', 'Hungarian');
INSERT INTO language (code, name) VALUES ('trk', 'Turkish');
INSERT INTO language (code, name) VALUES ('csy', 'Czech');

CREATE TABLE firmware (
    id SERIAL NOT NULL,
    version VARCHAR(3) NOT NULL,
    build INTEGER NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (build)
);
INSERT INTO firmware (version, build) VALUES ('2.0', 731);
INSERT INTO firmware (version, build) VALUES ('2.1', 844);
INSERT INTO firmware (version, build) VALUES ('2.2', 942);
INSERT INTO firmware (version, build) VALUES ('2.3', 1139);
INSERT INTO firmware (version, build) VALUES ('3.0', 1337);
INSERT INTO firmware (version, build) VALUES ('3.1', 1594);
INSERT INTO firmware (version, build) VALUES ('3.2', 1922);
INSERT INTO firmware (version, build) VALUES ('4.0', 2198);
INSERT INTO firmware (version, build) VALUES ('4.1', 2636);
INSERT INTO firmware (version, build) VALUES ('4.2', 3202);
INSERT INTO firmware (version, build) VALUES ('4.3', 3776);
INSERT INTO firmware (version, build) VALUES ('5.0', 4458);
INSERT INTO firmware (version, build) VALUES ('5.1', 5004);

CREATE TABLE service (
    id SERIAL NOT NULL,
    code VARCHAR(30) NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (code)
);
INSERT INTO service (code) VALUES ('apache-web');
INSERT INTO service (code) VALUES ('mysql');
INSERT INTO service (code) VALUES ('php_disable_safe_exec_dir');
INSERT INTO service (code) VALUES ('ssh');

CREATE TABLE package (
    id SERIAL NOT NULL,
    author_user_id INTEGER,
    name VARCHAR(50) NOT NULL,
    insert_date TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(author_user_id) REFERENCES "user" (id) ON DELETE SET NULL,
    UNIQUE (name)
);

CREATE TABLE user_role (
    user_id INTEGER,
    role_id INTEGER,
    FOREIGN KEY(role_id) REFERENCES role (id),
    FOREIGN KEY(user_id) REFERENCES "user" (id)
);

CREATE TABLE screenshot (
    id SERIAL NOT NULL,
    package_id INTEGER NOT NULL,
    path VARCHAR(100) NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(package_id) REFERENCES package (id)
);

CREATE TABLE version (
    id SERIAL NOT NULL,
    package_id INTEGER NOT NULL,
    version INTEGER NOT NULL,
    upstream_version VARCHAR(20) NOT NULL,
    changelog TEXT,
    report_url VARCHAR(255),
    distributor VARCHAR(50),
    distributor_url VARCHAR(255),
    maintainer VARCHAR(50),
    maintainer_url VARCHAR(255),
    dependencies VARCHAR(255),
    conf_dependencies VARCHAR(255),
    conflicts VARCHAR(255),
    conf_conflicts VARCHAR(255),
    install_wizard BOOLEAN,
    upgrade_wizard BOOLEAN,
    startable BOOLEAN,
    license TEXT,
    insert_date TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(package_id) REFERENCES package (id),
    UNIQUE (package_id, version)
);
CREATE INDEX ix_version_version ON version (version);

CREATE TABLE package_user_maintainer (
    package_id INTEGER,
    user_id INTEGER,
    FOREIGN KEY(package_id) REFERENCES package (id),
    FOREIGN KEY(user_id) REFERENCES "user" (id)
);

CREATE TABLE version_service_dependency (
    version_id INTEGER,
    service_id INTEGER,
    FOREIGN KEY(service_id) REFERENCES service (id),
    FOREIGN KEY(version_id) REFERENCES version (id)
);

CREATE TABLE build (
    id SERIAL NOT NULL,
    version_id INTEGER NOT NULL,
    firmware_id INTEGER NOT NULL,
    publisher_user_id INTEGER,
    checksum VARCHAR(32),
    extract_size INTEGER,
    path VARCHAR(100),
    md5 VARCHAR(32),
    insert_date TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    active BOOLEAN NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT build_firmware_id_fkey FOREIGN KEY(firmware_id) REFERENCES firmware (id),
    FOREIGN KEY(publisher_user_id) REFERENCES "user" (id),
    FOREIGN KEY(version_id) REFERENCES version (id)
);

CREATE TYPE icon_size AS ENUM ('72', '120', '256');

CREATE TABLE icon (
    id SERIAL NOT NULL,
    version_id INTEGER NOT NULL,
    size icon_size NOT NULL,
    path VARCHAR(100) NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(version_id) REFERENCES version (id),
    UNIQUE (version_id, size)
);

CREATE TABLE description (
    version_id INTEGER NOT NULL,
    language_id INTEGER NOT NULL,
    description TEXT NOT NULL,
    PRIMARY KEY (version_id, language_id),
    FOREIGN KEY(language_id) REFERENCES language (id),
    FOREIGN KEY(version_id) REFERENCES version (id)
);

CREATE TABLE displayname (
    version_id INTEGER NOT NULL,
    language_id INTEGER NOT NULL,
    displayname VARCHAR(50) NOT NULL,
    PRIMARY KEY (version_id, language_id),
    FOREIGN KEY(language_id) REFERENCES language (id),
    FOREIGN KEY(version_id) REFERENCES version (id)
);

CREATE TABLE build_architecture (
    build_id INTEGER,
    architecture_id INTEGER,
    FOREIGN KEY(architecture_id) REFERENCES architecture (id),
    FOREIGN KEY(build_id) REFERENCES build (id)
);

CREATE TABLE download (
    id SERIAL NOT NULL,
    build_id INTEGER NOT NULL,
    architecture_id INTEGER NOT NULL,
    firmware_build INTEGER NOT NULL,
    ip_address VARCHAR(46) NOT NULL,
    user_agent VARCHAR(255),
    date TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(architecture_id) REFERENCES architecture (id),
    FOREIGN KEY(build_id) REFERENCES build (id)
);

INSERT INTO alembic_version (version_num) VALUES ('26b4c36c11e');
END $ruspk$;
