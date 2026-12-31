//! `POST /api/packages`: publish a build, as used by spksrc.

use crate::kernel::{self, BuildRange};
use crate::spk::{self, Spk};
use crate::{AppData, DbConn, GNUPG_TIMESTAMP_URL, PGP_KEY_PATH, STORAGE_PATH};
use actix_web::http::StatusCode;
use actix_web::{HttpResponse, web};
use actix_web_httpauth::extractors::basic::BasicAuth;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, Bool, Integer, Nullable, Text};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Largest accepted upload, same as spkrepo.
pub const MAX_UPLOAD: usize = 170 * 1024 * 1024;

#[derive(Debug)]
pub enum UploadError {
    Status(StatusCode, String),
    Db(diesel::result::Error),
    Other(anyhow::Error),
}
impl From<diesel::result::Error> for UploadError {
    fn from(e: diesel::result::Error) -> Self {
        UploadError::Db(e)
    }
}
impl From<anyhow::Error> for UploadError {
    fn from(e: anyhow::Error) -> Self {
        UploadError::Other(e)
    }
}
impl UploadError {
    fn response(self) -> HttpResponse {
        use diesel::result::{DatabaseErrorKind, Error};
        let (status, message) = match self {
            UploadError::Status(status, message) => (status, message),
            UploadError::Db(Error::DatabaseError(DatabaseErrorKind::UniqueViolation, info)) => {
                let message = match info.constraint_name() {
                    Some("version_package_id_version_key") => "Version already exists",
                    Some("package_name_key") => "Package was created by another request",
                    _ => "Database constraint violation",
                };
                (StatusCode::CONFLICT, message.to_string())
            }
            UploadError::Db(e) => {
                error!("upload: {e:?}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Database error".to_string())
            }
            UploadError::Other(e) => {
                error!("upload: {e:?}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Failed to save files".to_string())
            }
        };
        HttpResponse::build(status).json(serde_json::json!({ "message": message }))
    }
}
fn fail<T>(status: StatusCode, message: impl Into<String>) -> Result<T, UploadError> {
    Err(UploadError::Status(status, message.into()))
}
fn invalid<T>(message: impl Into<String>) -> Result<T, UploadError> {
    fail(StatusCode::UNPROCESSABLE_ENTITY, message)
}

#[derive(Serialize)]
struct Uploaded {
    package: String,
    version: String,
    firmware: String,
    architectures: Vec<String>,
}

struct Actor {
    id: i32,
    package_admin: bool,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Integer)]
    id: i32,
}

/// The active developer owning this API key.
fn authenticate(conn: &mut DbConn, api_key: &str) -> Result<Actor, UploadError> {
    #[derive(QueryableByName)]
    struct ActorRow {
        #[diesel(sql_type = Integer)]
        id: i32,
        #[diesel(sql_type = Array<Text>)]
        roles: Vec<String>,
    }
    let user: Option<ActorRow> = sql_query(
        r#"SELECT u.id, ARRAY(SELECT r.name::text FROM user_role ur JOIN role r ON r.id = ur.role_id
                              WHERE ur.user_id = u.id) AS roles
           FROM "user" u WHERE u.api_key = $1 AND u.active"#,
    )
    .bind::<Text, _>(api_key)
    .get_result(conn)
    .optional()?;
    let has = |u: &ActorRow, role: &str| u.roles.iter().any(|r| r == role);
    match user {
        Some(u) if has(&u, "developer") => Ok(Actor {
            id: u.id,
            package_admin: has(&u, "package_admin"),
        }),
        _ => fail(StatusCode::UNAUTHORIZED, "Invalid API key"),
    }
}

/// Look up the ids of `codes` in a table with a `code` column, in order.
/// Returns the first unknown code as an error.
fn find_ids<'a>(
    conn: &mut DbConn,
    table: &str,
    codes: impl Iterator<Item = &'a str>,
) -> Result<Result<Vec<i32>, String>, UploadError> {
    let mut ids = Vec::new();
    for code in codes {
        let row: Option<IdRow> = sql_query(format!("SELECT id FROM {table} WHERE code = $1"))
            .bind::<Text, _>(code)
            .get_result(conn)
            .optional()?;
        match row {
            Some(row) => ids.push(row.id),
            None => return Ok(Err(code.to_string())),
        }
    }
    Ok(Ok(ids))
}

struct Firmware {
    id: i32,
    build: i32,
    name: String,
}

fn find_firmware(conn: &mut DbConn, value: &str) -> Result<Firmware, UploadError> {
    #[derive(QueryableByName)]
    struct FirmwareRow {
        #[diesel(sql_type = Integer)]
        id: i32,
        #[diesel(sql_type = Text)]
        name: String,
    }
    let Some((_, build)) = kernel::parse_firmware(value) else {
        return invalid(format!("Invalid firmware value: {value}"));
    };
    let row: Option<FirmwareRow> =
        sql_query("SELECT id, version || '-' || build AS name FROM firmware WHERE build = $1")
            .bind::<Integer, _>(build)
            .get_result(conn)
            .optional()?;
    match row {
        Some(row) => Ok(Firmware {
            id: row.id,
            build,
            name: row.name,
        }),
        None => invalid(format!("Unknown firmware: {value}")),
    }
}

#[derive(QueryableByName)]
struct VersionRow {
    #[diesel(sql_type = Integer)]
    id: i32,
    #[diesel(sql_type = Text)]
    upstream_version: String,
    #[diesel(sql_type = Nullable<Text>)]
    report_url: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    distributor: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    distributor_url: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    maintainer: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    maintainer_url: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    license: Option<String>,
    #[diesel(sql_type = Array<Text>)]
    services: Vec<String>,
    #[diesel(sql_type = Array<Text>)]
    languages: Vec<String>,
    #[diesel(sql_type = Array<Text>)]
    displaynames: Vec<String>,
}

/// All builds of a version have to agree on version-level metadata.
fn check_metadata(
    db: &VersionRow,
    spk: &Spk,
    upstream: &str,
    names: &BTreeMap<String, String>,
) -> Result<(), UploadError> {
    let mut mismatches = Vec::new();
    let mut check = |field: &str, spk: Option<&str>, db: Option<&str>| {
        if spk != db {
            mismatches.push(format!("  - {field}: SPK has {spk:?}, DB has {db:?}"));
        }
    };
    check("upstream_version", Some(upstream), Some(&db.upstream_version));
    check("report_url", spk.get("report_url"), db.report_url.as_deref());
    check("distributor", spk.get("distributor"), db.distributor.as_deref());
    check(
        "distributor_url",
        spk.get("distributor_url"),
        db.distributor_url.as_deref(),
    );
    check("maintainer", spk.get("maintainer"), db.maintainer.as_deref());
    check(
        "maintainer_url",
        spk.get("maintainer_url"),
        db.maintainer_url.as_deref(),
    );
    check("license", spk.license.as_deref(), db.license.as_deref());

    let incoming: BTreeSet<&str> = services(spk).collect();
    let existing: BTreeSet<&str> = db.services.iter().map(String::as_str).collect();
    if incoming != existing {
        mismatches.push(format!(
            "  - service_dependencies: SPK has {incoming:?}, DB has {existing:?}"
        ));
    }
    let existing: BTreeMap<String, String> = db
        .languages
        .iter()
        .cloned()
        .zip(db.displaynames.iter().cloned())
        .collect();
    if *names != existing {
        mismatches.push(format!("  - displaynames: SPK has {names:?}, DB has {existing:?}"));
    }
    if mismatches.is_empty() {
        return Ok(());
    }
    invalid(format!(
        "SPK version-level metadata conflicts with existing builds:\n{}",
        mismatches.join("\n")
    ))
}

fn services(spk: &Spk) -> impl Iterator<Item = &str> {
    spk.get("install_dep_services").unwrap_or_default().split_whitespace()
}

/// Files written for an upload; removed again unless the upload succeeds.
/// Only removes what this upload created, never files that were there before.
#[derive(Default)]
struct NewFiles {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    keep: bool,
}
impl NewFiles {
    fn create_dir(&mut self, dir: &Path) -> std::io::Result<()> {
        if !dir.exists() {
            std::fs::create_dir(dir)?;
            self.dirs.push(dir.to_path_buf());
        }
        Ok(())
    }
    fn write(&mut self, path: PathBuf, data: &[u8]) -> std::io::Result<()> {
        if !path.exists() {
            self.files.push(path.clone());
        }
        std::fs::write(path, data)
    }
}
impl Drop for NewFiles {
    fn drop(&mut self) {
        if !self.keep {
            self.files.iter().for_each(|f| drop(std::fs::remove_file(f)));
            self.dirs.iter().rev().for_each(|d| drop(std::fs::remove_dir(d)));
        }
    }
}

/// Validate the package and, when `save` is set, store it. Must run inside a
/// transaction, which the caller rolls back on error.
fn publish(
    conn: &mut DbConn,
    spk: &Spk,
    data: &[u8],
    actor: &Actor,
    save: Option<&mut NewFiles>,
) -> Result<Uploaded, UploadError> {
    // INFO keys checked by Spk::parse
    let (name, raw_version) = (&spk.info["package"], &spk.info["version"]);

    let mut archs: Vec<String> = Vec::new();
    for arch in spk.info["arch"].split_whitespace().map(kernel::arch_from_syno) {
        if !archs.iter().any(|a| a == arch) {
            archs.push(arch.to_string());
        }
    }
    if archs.is_empty() {
        return invalid("Missing 'arch' field in INFO");
    }
    let arch_ids = match find_ids(conn, "architecture", archs.iter().map(String::as_str))? {
        Ok(ids) => ids,
        Err(code) => return invalid(format!("Unknown architecture: {code}")),
    };
    if let Some(code) = archs.iter().find(|a| !kernel::is_valid_arch_code(a)) {
        return invalid(format!("Invalid architecture code: {code}"));
    }

    let present = |key: &str| spk.get(key).filter(|v| !v.is_empty());
    let Some(firmware) = present("firmware").or(present("os_min_ver")) else {
        return invalid("Missing firmware information in INFO");
    };
    let firmware = find_firmware(conn, firmware)?;
    let firmware_max = present("os_max_ver").map(|v| find_firmware(conn, v)).transpose()?;
    if firmware_max.as_ref().is_some_and(|max| max.build < firmware.build) {
        return invalid("Maximum firmware must be greater than or equal to minimum firmware");
    }

    // one upload per package at a time: the checks below and the files on disk
    // have to stay consistent with each other
    sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind::<Text, _>(name)
        .execute(conn)?;

    #[derive(QueryableByName)]
    struct PackageRow {
        #[diesel(sql_type = Integer)]
        id: i32,
        #[diesel(sql_type = Bool)]
        maintainer: bool,
    }
    let package: Option<PackageRow> = sql_query(
        "SELECT p.id, EXISTS (SELECT 1 FROM package_user_maintainer m WHERE m.package_id = p.id AND m.user_id = $2) AS maintainer
         FROM package p WHERE p.name = $1",
    )
    .bind::<Text, _>(name)
    .bind::<Integer, _>(actor.id)
    .get_result(conn)
    .optional()?;
    if !actor.package_admin {
        match &package {
            None => return fail(StatusCode::FORBIDDEN, "Insufficient permissions to create new packages"),
            Some(p) if !p.maintainer => return fail(StatusCode::FORBIDDEN, "Insufficient permissions on this package"),
            _ => {}
        }
    }

    let Some((upstream, revision)) = kernel::parse_version(raw_version) else {
        return invalid("Invalid version");
    };
    let names = kernel::localized(&spk.info, "displayname", true);
    let descriptions = kernel::localized(&spk.info, "description", false);

    let version: Option<VersionRow> = match &package {
        None => None,
        Some(p) => sql_query(
            "SELECT v.id, v.upstream_version, v.report_url, v.distributor, v.distributor_url, v.maintainer,
                    v.maintainer_url, v.license,
                    ARRAY(SELECT s.code::text FROM version_service_dependency d JOIN service s ON s.id = d.service_id
                          WHERE d.version_id = v.id) AS services,
                    ARRAY(SELECT l.code::text FROM displayname n JOIN language l ON l.id = n.language_id
                          WHERE n.version_id = v.id ORDER BY l.id) AS languages,
                    ARRAY(SELECT n.displayname::text FROM displayname n WHERE n.version_id = v.id
                          ORDER BY n.language_id) AS displaynames
             FROM version v WHERE v.package_id = $1 AND v.version = $2",
        )
        .bind::<Integer, _>(p.id)
        .bind::<Integer, _>(revision)
        .get_result(conn)
        .optional()?,
    };
    if let Some(version) = &version {
        check_metadata(version, spk, upstream, &names)?;
    }
    let service_ids = match find_ids(conn, "service", services(spk))? {
        Ok(ids) => ids,
        Err(code) => return invalid(format!("Unknown dependent service: {code}")),
    };
    let Ok(name_languages) = find_ids(conn, "language", names.keys().map(String::as_str))? else {
        return invalid("Unknown INFO displayname language");
    };
    let Ok(description_languages) = find_ids(conn, "language", descriptions.keys().map(String::as_str))? else {
        return invalid("Unknown INFO description language");
    };

    if let Some(version) = &version {
        #[derive(QueryableByName)]
        struct RangeRow {
            #[diesel(sql_type = Array<Text>)]
            archs: Vec<String>,
            #[diesel(sql_type = Integer)]
            min: i32,
            #[diesel(sql_type = Nullable<Integer>)]
            max: Option<i32>,
        }
        let existing: Vec<RangeRow> = sql_query(
            "SELECT ARRAY(SELECT a.code::text FROM build_architecture ba JOIN architecture a ON a.id = ba.architecture_id
                          WHERE ba.build_id = b.id) AS archs, fmin.build AS min, fmax.build AS max
             FROM build b JOIN firmware fmin ON fmin.id = b.firmware_min_id
             LEFT JOIN firmware fmax ON fmax.id = b.firmware_max_id WHERE b.version_id = $1",
        )
        .bind::<Integer, _>(version.id)
        .load(conn)?;
        let existing: Vec<BuildRange> = existing
            .into_iter()
            .map(|r| BuildRange {
                archs: r.archs.into_iter().collect(),
                min: r.min,
                max: r.max,
            })
            .collect();
        let candidate = BuildRange {
            archs: archs.iter().cloned().collect(),
            min: firmware.build,
            max: firmware_max.as_ref().map(|f| f.build),
        };
        let conflicts = kernel::conflicting_archs(&existing, &candidate);
        if !conflicts.is_empty() {
            let conflicts = conflicts.into_iter().collect::<Vec<_>>().join(", ");
            return fail(StatusCode::CONFLICT, format!("Conflicting architectures: {conflicts}"));
        }
    }

    let result = Uploaded {
        package: name.clone(),
        version: raw_version.clone(),
        firmware: firmware.name.clone(),
        architectures: archs.clone(),
    };
    let Some(new_files) = save else {
        return Ok(result);
    };

    let package_id = match package {
        Some(p) => p.id,
        None => {
            let row: IdRow = sql_query(
                "INSERT INTO package (author_user_id, name, insert_date) VALUES ($1, $2, now() AT TIME ZONE 'utc') RETURNING id",
            )
            .bind::<Integer, _>(actor.id)
            .bind::<Text, _>(name)
            .get_result(conn)?;
            row.id
        }
    };
    let base = Path::new(&*STORAGE_PATH);
    let directory = base.join(name).join(revision.to_string());
    let io = |e: std::io::Error| UploadError::Other(e.into());
    std::fs::create_dir_all(base).map_err(io)?;
    new_files.create_dir(&base.join(name)).map_err(io)?;
    new_files.create_dir(&directory).map_err(io)?;

    let version_id = match version {
        Some(v) => v.id,
        None => {
            let row: IdRow = sql_query(
                "INSERT INTO version (package_id, version, upstream_version, report_url, distributor, distributor_url,
                                      maintainer, maintainer_url, license, insert_date)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now() AT TIME ZONE 'utc') RETURNING id",
            )
            .bind::<Integer, _>(package_id)
            .bind::<Integer, _>(revision)
            .bind::<Text, _>(upstream)
            .bind::<Nullable<Text>, _>(spk.get("report_url"))
            .bind::<Nullable<Text>, _>(spk.get("distributor"))
            .bind::<Nullable<Text>, _>(spk.get("distributor_url"))
            .bind::<Nullable<Text>, _>(spk.get("maintainer"))
            .bind::<Nullable<Text>, _>(spk.get("maintainer_url"))
            .bind::<Nullable<Text>, _>(spk.license.as_deref())
            .get_result(conn)?;
            sql_query("INSERT INTO version_service_dependency (version_id, service_id) SELECT $1, unnest($2)")
                .bind::<Integer, _>(row.id)
                .bind::<Array<Integer>, _>(&service_ids)
                .execute(conn)?;
            sql_query(
                "INSERT INTO displayname (version_id, language_id, displayname) SELECT $1, * FROM unnest($2, $3)",
            )
            .bind::<Integer, _>(row.id)
            .bind::<Array<Integer>, _>(&name_languages)
            .bind::<Array<Text>, _>(names.values().collect::<Vec<_>>())
            .execute(conn)?;
            for (size, png) in &spk.icons {
                let file = format!("icon_{size}.png");
                sql_query("INSERT INTO icon (version_id, size, path) VALUES ($1, $2::icon_size, $3)")
                    .bind::<Integer, _>(row.id)
                    .bind::<Text, _>(size)
                    .bind::<Text, _>(format!("{name}/{revision}/{file}"))
                    .execute(conn)?;
                new_files.write(directory.join(file), png).map_err(io)?;
            }
            row.id
        }
    };

    let filename = kernel::build_filename(name, revision, firmware.build, &archs);
    let build: IdRow = sql_query(
        "INSERT INTO build (version_id, publisher_user_id, checksum, path, md5, size, changelog, firmware_min_id,
                            firmware_max_id, install_wizard, upgrade_wizard, startable, signed, active, insert_date)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, false, now() AT TIME ZONE 'utc') RETURNING id",
    )
    .bind::<Integer, _>(version_id)
    .bind::<Integer, _>(actor.id)
    .bind::<Nullable<Text>, _>(spk.get("checksum"))
    .bind::<Text, _>(format!("{name}/{revision}/{filename}"))
    .bind::<Text, _>(format!("{:x}", md5::compute(data)))
    .bind::<Integer, _>(data.len() as i32)
    .bind::<Nullable<Text>, _>(spk.get("changelog"))
    .bind::<Integer, _>(firmware.id)
    .bind::<Nullable<Integer>, _>(firmware_max.map(|f| f.id))
    .bind::<Bool, _>(spk.wizards.contains("install"))
    .bind::<Bool, _>(spk.wizards.contains("upgrade"))
    .bind::<Bool, _>(spk.startable())
    .bind::<Bool, _>(spk.signature.is_some())
    .get_result(conn)?;
    sql_query("INSERT INTO build_architecture (build_id, architecture_id) SELECT $1, unnest($2)")
        .bind::<Integer, _>(build.id)
        .bind::<Array<Integer>, _>(&arch_ids)
        .execute(conn)?;
    sql_query("INSERT INTO build_description (build_id, language_id, description) SELECT $1, * FROM unnest($2, $3)")
        .bind::<Integer, _>(build.id)
        .bind::<Array<Integer>, _>(&description_languages)
        .bind::<Array<Text>, _>(descriptions.values().collect::<Vec<_>>())
        .execute(conn)?;
    sql_query(
        "INSERT INTO buildmanifest (build_id, dependencies, conf_dependencies, conflicts, conf_conflicts, conf_privilege, conf_resource)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind::<Integer, _>(build.id)
    .bind::<Nullable<Text>, _>(spk.get("install_dep_packages"))
    .bind::<Nullable<Text>, _>(spk.conf_dependencies.as_deref())
    .bind::<Nullable<Text>, _>(spk.get("install_conflict_packages"))
    .bind::<Nullable<Text>, _>(spk.conf_conflicts.as_deref())
    .bind::<Nullable<Text>, _>(spk.conf_privilege.as_deref())
    .bind::<Nullable<Text>, _>(spk.conf_resource.as_deref())
    .execute(conn)?;
    new_files.write(directory.join(filename), data).map_err(io)?;
    Ok(result)
}

async fn upload(auth: BasicAuth, body: web::Bytes, data: web::Data<AppData>) -> Result<Uploaded, UploadError> {
    let blocking = |e: actix_web::error::BlockingError| UploadError::Other(e.into());
    let sign = Path::new(&*PGP_KEY_PATH).exists();

    let shared = data.clone();
    let (actor, body) = web::block(move || -> Result<_, UploadError> {
        let mut conn = shared.pool.get().map_err(anyhow::Error::from)?;
        let actor = authenticate(&mut conn, auth.user_id())?;
        if body.is_empty() {
            return fail(StatusCode::BAD_REQUEST, "No data to process");
        }
        let spk = parse(&body)?;
        if spk.signature.is_some() {
            return invalid("Package contains a signature");
        }
        if sign {
            // find problems before bothering the timestamp server
            conn.transaction(|conn| publish(conn, &spk, &body, &actor, None))?;
        }
        Ok((actor, body.to_vec()))
    })
    .await
    .map_err(blocking)??;

    let body = if sign {
        spk::sign(body, &PGP_KEY_PATH, &GNUPG_TIMESTAMP_URL)
            .await
            .map_err(|e| {
                error!("upload: {e:?}");
                UploadError::Status(StatusCode::INTERNAL_SERVER_ERROR, "Failed to sign package".to_string())
            })?
    } else {
        body
    };

    web::block(move || {
        let mut conn = data.pool.get().map_err(anyhow::Error::from)?;
        let spk = parse(&body)?;
        let mut files = NewFiles::default();
        let result = conn.transaction(|conn| publish(conn, &spk, &body, &actor, Some(&mut files)));
        files.keep = result.is_ok();
        result
    })
    .await
    .map_err(blocking)?
}

fn parse(data: &[u8]) -> Result<Spk, UploadError> {
    Spk::parse(data).or_else(|e| invalid(e.0))
}

pub async fn post(auth: BasicAuth, body: web::Bytes, data: web::Data<AppData>) -> HttpResponse {
    match upload(auth, body, data).await {
        Ok(result) => HttpResponse::Created().json(result),
        Err(e) => e.response(),
    }
}
