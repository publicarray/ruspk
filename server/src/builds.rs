//! Admin operations on stored builds: activation, signing, object storage,
//! resynchronisation and deletion.

use crate::spk::{self, Spk};
use crate::{AppData, DbConn, GNUPG_TIMESTAMP_URL, PGP_KEY_PATH, STORAGE_PATH, cdn, filestorage, kernel};
use actix_web::web;
use anyhow::{Context, Result, bail};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, Bool, Integer, Nullable, Text};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(QueryableByName, Debug, Clone)]
pub struct Target {
    #[diesel(sql_type = Integer)]
    pub id: i32,
    #[diesel(sql_type = Nullable<Text>)]
    path: Option<String>,
    #[diesel(sql_type = Text)]
    storage: String,
    #[diesel(sql_type = Bool)]
    signed: bool,
    #[diesel(sql_type = Bool)]
    active: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Activate,
    Deactivate,
    Sign,
    Unsign,
    Upload,
    Rehome,
    ResyncInfo,
    ResyncFile,
}

#[derive(Serialize, Debug)]
pub struct Outcome {
    pub build_id: i32,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

enum Done {
    Ok,
    Skipped(&'static str),
}

/// The builds a user may act on. Developers are limited to packages they
/// maintain; `username` is `None` for package admins.
pub fn select(
    conn: &mut DbConn,
    build_ids: &[i32],
    version_ids: &[i32],
    username: Option<&str>,
) -> QueryResult<Vec<Target>> {
    sql_query(
        r#"SELECT b.id, b.path, b.storage::text AS storage, b.signed, b.active
           FROM build b JOIN version v ON v.id = b.version_id
           WHERE (b.id = ANY($1) OR b.version_id = ANY($2))
             AND ($3 IS NULL OR EXISTS (SELECT 1 FROM package_user_maintainer m JOIN "user" u ON u.id = m.user_id
                                        WHERE m.package_id = v.package_id AND u.username = $3))
           ORDER BY b.id"#,
    )
    .bind::<Array<Integer>, _>(build_ids)
    .bind::<Array<Integer>, _>(version_ids)
    .bind::<Nullable<Text>, _>(username)
    .load(conn)
}

pub async fn run(data: web::Data<AppData>, action: Action, targets: Vec<Target>) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for target in targets {
        let build_id = target.id;
        let (status, message) = match run_one(&data, action, target).await {
            Ok(Done::Ok) => ("ok", None),
            Ok(Done::Skipped(why)) => ("skipped", Some(why.to_string())),
            Err(e) => {
                warn!("{action:?} build {build_id}: {e:?}");
                ("error", Some(e.to_string()))
            }
        };
        outcomes.push(Outcome {
            build_id,
            status,
            message,
        });
    }
    data.cache.clear();
    outcomes
}

fn signing_enabled() -> bool {
    Path::new(&*PGP_KEY_PATH).exists()
}

fn local(path: &str) -> PathBuf {
    Path::new(&*STORAGE_PATH).join(path)
}

fn sidecar_path(path: &str) -> PathBuf {
    local(&format!("{path}.json"))
}

/// Replace a file without ever exposing a half-written one.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_file_name(format!(".ruspk-{}.tmp", rand::random::<u64>()));
    let result = std::fs::write(&tmp, data).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(result?)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    web::block(f).await?
}

/// Run a query with a pooled connection off the async threads.
async fn db<T: Send + 'static>(
    data: &web::Data<AppData>,
    f: impl FnOnce(&mut DbConn) -> Result<T> + Send + 'static,
) -> Result<T> {
    let data = data.clone();
    blocking(move || f(&mut *data.pool.get().map(Box::new)?)).await
}

async fn set_flag(data: &web::Data<AppData>, id: i32, column: &'static str, value: bool) -> Result<()> {
    db(data, move |conn| {
        sql_query(format!("UPDATE build SET {column} = $2 WHERE id = $1"))
            .bind::<Integer, _>(id)
            .bind::<Bool, _>(value)
            .execute(conn)?;
        Ok(())
    })
    .await
}

fn set_file_info(conn: &mut DbConn, id: i32, md5: &str, size: i32) -> QueryResult<usize> {
    sql_query("UPDATE build SET md5 = $2, size = $3 WHERE id = $1")
        .bind::<Integer, _>(id)
        .bind::<Text, _>(md5)
        .bind::<Integer, _>(size)
        .execute(conn)
}

/// Store a changed archive together with its checksum and signature state.
async fn replace_file(data: &web::Data<AppData>, id: i32, path: String, content: Vec<u8>, signed: bool) -> Result<()> {
    db(data, move |conn| {
        conn.transaction(|conn| {
            set_file_info(conn, id, &format!("{:x}", md5::compute(&content)), content.len() as i32)?;
            sql_query("UPDATE build SET signed = $2 WHERE id = $1")
                .bind::<Integer, _>(id)
                .bind::<Bool, _>(signed)
                .execute(conn)?;
            write_atomic(&local(&path), &content)
        })
    })
    .await
}

async fn run_one(data: &web::Data<AppData>, action: Action, t: Target) -> Result<Done> {
    let Some(path) = t.path.clone() else {
        return Ok(Done::Skipped("Build has no file"));
    };
    let is_local = t.storage == "local";
    let file = local(&path);
    let read = || {
        let file = file.clone();
        blocking(move || spk::read(&file).context("File not found on disk"))
    };
    let has_signature = |content: &[u8]| Spk::parse(content).map(|s| s.signature.is_some());

    match action {
        Action::Deactivate => set_flag(data, t.id, "active", false).await?,
        Action::Activate => {
            let mut signed = t.signed;
            if !signed && is_local && file.exists() && has_signature(&read().await?).unwrap_or(false) {
                set_flag(data, t.id, "signed", true).await?;
                signed = true;
            }
            // Signing is optional in ruspk: DSM 7 no longer checks signatures
            if !signed && signing_enabled() {
                bail!("Build has no signature and cannot be activated");
            }
            set_flag(data, t.id, "active", true).await?;
            if is_local && signed && filestorage::enabled() {
                push(data, t.id, path)
                    .await
                    .context("Activated, but the upload to object storage failed")?;
            }
        }
        Action::Sign => {
            if !is_local {
                bail!("Build must be re-homed before signing");
            }
            let content = read().await?;
            if has_signature(&content)? {
                if t.signed {
                    return Ok(Done::Skipped("Already signed"));
                }
                set_flag(data, t.id, "signed", true).await?;
                return Ok(Done::Ok);
            }
            if !signing_enabled() {
                bail!("No signing key configured");
            }
            let signed = spk::sign(content, &PGP_KEY_PATH, &GNUPG_TIMESTAMP_URL).await?;
            replace_file(data, t.id, path, signed, true).await?;
        }
        Action::Unsign => {
            if !is_local {
                bail!("Build must be re-homed before unsigning");
            }
            if t.active {
                bail!("Build must be deactivated before unsigning");
            }
            let content = read().await?;
            if !has_signature(&content)? {
                return Ok(Done::Skipped("Not signed"));
            }
            let content = blocking(move || spk::unsign(&content)).await?;
            replace_file(data, t.id, path, content, false).await?;
        }
        Action::Upload => {
            if !is_local {
                return Ok(Done::Skipped("Already in object storage"));
            }
            if !t.signed && !has_signature(&read().await?)? {
                bail!("Build is not signed");
            }
            push(data, t.id, path).await?;
        }
        Action::Rehome => {
            if is_local {
                return Ok(Done::Skipped("Already local"));
            }
            if t.active {
                bail!("Build must be deactivated before re-homing");
            }
            let content = filestorage::get(&path).await?;
            let sidecar = sidecar_path(&path);
            blocking(move || {
                std::fs::create_dir_all(file.parent().context("invalid path")?)?;
                write_atomic(&file, &content)
            })
            .await?;
            set_storage(data, t.id, "local").await?;
            let _ = std::fs::remove_file(sidecar);
            filestorage::delete(&path).await?;
            cdn::purge(vec![path]);
        }
        Action::ResyncFile => {
            let id = t.id;
            db(data, move |conn| {
                let (md5, size) = match read_sidecar(&path)? {
                    Some(sidecar) => (sidecar.calculated.md5, sidecar.calculated.size),
                    None => {
                        let content = spk::read(&local(&path)).context("File not found on disk")?;
                        (format!("{:x}", md5::compute(&content)), content.len() as i32)
                    }
                };
                set_file_info(conn, id, &md5, size)?;
                Ok(())
            })
            .await?
        }
        Action::ResyncInfo => {
            let id = t.id;
            db(data, move |conn| {
                let stored = Stored::load(&path)?.context("File not found on disk")?;
                conn.transaction(|conn| resync_info(conn, id, &stored))
            })
            .await?
        }
    }
    Ok(Done::Ok)
}

async fn set_storage(data: &web::Data<AppData>, id: i32, location: &'static str) -> Result<()> {
    db(data, move |conn| {
        sql_query("UPDATE build SET storage = $2::storage_location WHERE id = $1")
            .bind::<Integer, _>(id)
            .bind::<Text, _>(location)
            .execute(conn)?;
        Ok(())
    })
    .await
}

/// Metadata kept next to where the archive used to be once it moved to object
/// storage. The format is shared with spkrepo.
#[derive(Serialize, Deserialize)]
struct Sidecar {
    info: serde_json::Value,
    derived: serde_json::Value,
    calculated: Calculated,
}
#[derive(Serialize, Deserialize)]
struct Calculated {
    md5: String,
    sha256: String,
    size: i32,
    uploaded_at: String,
    object_storage_key: String,
    sidecar_version: i32,
}

fn read_sidecar(path: &str) -> Result<Option<Sidecar>> {
    match std::fs::read(sidecar_path(path)) {
        Ok(raw) => Ok(Some(serde_json::from_slice(&raw).context("Invalid sidecar")?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Metadata of a build from its sidecar or, if there is none, its archive.
struct Stored {
    spk: Spk,
    md5: String,
    size: i32,
    /// Sidecars lack the conf files and icons
    complete: bool,
}

impl Stored {
    fn load(path: &str) -> Result<Option<Stored>> {
        if let Some(Sidecar {
            info,
            derived,
            calculated,
        }) = read_sidecar(path)?
        {
            let mut spk = Spk {
                info: serde_json::from_value(info)?,
                ..Default::default()
            };
            for wizard in ["install", "upgrade"] {
                if derived[format!("{wizard}_wizard")] == true {
                    spk.wizards.insert(wizard.to_string());
                }
            }
            spk.license = derived["license"].as_str().map(str::to_string);
            // only signed builds are moved to object storage
            spk.signature = Some(String::new());
            return Ok(Some(Stored {
                spk,
                md5: calculated.md5,
                size: calculated.size,
                complete: false,
            }));
        }
        match spk::read(&local(path)) {
            Ok(content) => Ok(Some(Stored {
                spk: Spk::parse(&content)?,
                md5: format!("{:x}", md5::compute(&content)),
                size: content.len() as i32,
                complete: true,
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

/// Move a local archive to object storage. The local copy is removed last.
async fn push(data: &web::Data<AppData>, id: i32, path: String) -> Result<()> {
    if !filestorage::enabled() {
        bail!("Object storage is not configured");
    }
    let key = path.clone();
    let (content, sidecar) = blocking(move || {
        let content = spk::read(&local(&key)).context("File not found on disk")?;
        let spk = Spk::parse(&content)?;
        let sidecar = Sidecar {
            info: serde_json::to_value(&spk.info)?,
            derived: serde_json::json!({
                "install_wizard": spk.wizards.contains("install"),
                "upgrade_wizard": spk.wizards.contains("upgrade"),
                "startable": spk.startable(),
                "license": spk.license,
            }),
            calculated: Calculated {
                md5: format!("{:x}", md5::compute(&content)),
                sha256: kernel::hex(&Sha256::digest(&content)),
                size: content.len() as i32,
                uploaded_at: chrono::Utc::now().to_rfc3339(),
                object_storage_key: key,
                sidecar_version: 1,
            },
        };
        Ok((content, sidecar))
    })
    .await?;
    filestorage::put(&path, &content).await?;
    let file = path.clone();
    db(data, move |conn| {
        write_atomic(&sidecar_path(&file), &serde_json::to_vec_pretty(&sidecar)?)?;
        let result = conn.transaction(|conn| {
            set_file_info(conn, id, &sidecar.calculated.md5, sidecar.calculated.size)?;
            sql_query("UPDATE build SET storage = 'remote', signed = true WHERE id = $1")
                .bind::<Integer, _>(id)
                .execute(conn)
        });
        if let Err(e) = result {
            let _ = std::fs::remove_file(sidecar_path(&file));
            return Err(e.into());
        }
        let _ = std::fs::remove_file(local(&file));
        Ok(())
    })
    .await?;
    cdn::purge(vec![path]);
    Ok(())
}

/// Reapply the metadata of an archive to its build and version.
fn resync_info(conn: &mut DbConn, id: i32, stored: &Stored) -> Result<()> {
    let spk = &stored.spk;
    #[derive(QueryableByName)]
    struct Identity {
        #[diesel(sql_type = Integer)]
        version_id: i32,
        #[diesel(sql_type = Text)]
        package: String,
        #[diesel(sql_type = Integer)]
        version: i32,
    }
    #[derive(QueryableByName)]
    struct Sibling {
        #[diesel(sql_type = Text)]
        path: String,
    }
    let db: Identity = sql_query(
        "SELECT v.id AS version_id, p.name AS package, v.version FROM build b
         JOIN version v ON v.id = b.version_id JOIN package p ON p.id = v.package_id WHERE b.id = $1",
    )
    .bind::<Integer, _>(id)
    .get_result(conn)?;
    if spk.get("package") != Some(&db.package) {
        bail!("INFO package does not match build package");
    }
    let (upstream, revision) = spk
        .get("version")
        .and_then(kernel::parse_version)
        .context("Invalid INFO version value")?;
    if revision != db.version {
        bail!("INFO version does not match build version");
    }

    // version-level fields are shared, so every build on disk has to agree
    let siblings: Vec<Sibling> =
        sql_query("SELECT path FROM build WHERE version_id = $1 AND id <> $2 AND path IS NOT NULL")
            .bind::<Integer, _>(db.version_id)
            .bind::<Integer, _>(id)
            .load(conn)?;
    for sibling in siblings {
        if let Some(other) = Stored::load(&sibling.path)?
            && version_metadata(&other.spk) != version_metadata(spk)
        {
            bail!("Version-level metadata differs from {}", sibling.path);
        }
    }

    sql_query(
        "UPDATE version SET upstream_version = $2, report_url = $3, distributor = $4, distributor_url = $5,
                maintainer = $6, maintainer_url = $7, license = $8 WHERE id = $1",
    )
    .bind::<Integer, _>(db.version_id)
    .bind::<Text, _>(upstream)
    .bind::<Nullable<Text>, _>(spk.get("report_url"))
    .bind::<Nullable<Text>, _>(spk.get("distributor"))
    .bind::<Nullable<Text>, _>(spk.get("distributor_url"))
    .bind::<Nullable<Text>, _>(spk.get("maintainer"))
    .bind::<Nullable<Text>, _>(spk.get("maintainer_url"))
    .bind::<Nullable<Text>, _>(spk.license.as_deref())
    .execute(conn)?;
    sql_query(
        "UPDATE build SET changelog = $2, checksum = $3, install_wizard = $4, upgrade_wizard = $5, startable = $6,
                signed = $7 WHERE id = $1",
    )
    .bind::<Integer, _>(id)
    .bind::<Nullable<Text>, _>(spk.get("changelog"))
    .bind::<Nullable<Text>, _>(spk.get("checksum"))
    .bind::<Bool, _>(spk.wizards.contains("install"))
    .bind::<Bool, _>(spk.wizards.contains("upgrade"))
    .bind::<Bool, _>(spk.startable())
    .bind::<Bool, _>(spk.signature.is_some())
    .execute(conn)?;
    set_file_info(conn, id, &stored.md5, stored.size)?;
    let services: Vec<&str> = spk
        .get("install_dep_services")
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    sql_query("DELETE FROM version_service_dependency WHERE version_id = $1")
        .bind::<Integer, _>(db.version_id)
        .execute(conn)?;
    let found = sql_query(
        "INSERT INTO version_service_dependency (version_id, service_id) SELECT $1, id FROM service WHERE code = ANY($2)",
    )
    .bind::<Integer, _>(db.version_id)
    .bind::<Array<Text>, _>(&services)
    .execute(conn)?;
    if found != services.iter().collect::<std::collections::BTreeSet<_>>().len() {
        bail!("Unknown dependent service in: {}", services.join(" "));
    }

    for (table, owner, owner_id, column, values) in [
        (
            "displayname",
            "version_id",
            db.version_id,
            "displayname",
            kernel::localized(&spk.info, "displayname", true),
        ),
        (
            "build_description",
            "build_id",
            id,
            "description",
            kernel::localized(&spk.info, "description", false),
        ),
    ] {
        sql_query(format!("DELETE FROM {table} WHERE {owner} = $1"))
            .bind::<Integer, _>(owner_id)
            .execute(conn)?;
        for (language, value) in values {
            let added = sql_query(format!(
                "INSERT INTO {table} ({owner}, language_id, {column}) SELECT $1, id, $3 FROM language WHERE code = $2"
            ))
            .bind::<Integer, _>(owner_id)
            .bind::<Text, _>(&language)
            .bind::<Text, _>(value)
            .execute(conn)?;
            if added == 0 {
                bail!("Unknown INFO {column} language: {language}");
            }
        }
    }
    if !stored.complete {
        return Ok(());
    }
    sql_query("DELETE FROM icon WHERE version_id = $1")
        .bind::<Integer, _>(db.version_id)
        .execute(conn)?;
    for (size, png) in &spk.icons {
        let path = format!("{}/{}/icon_{size}.png", db.package, db.version);
        sql_query("INSERT INTO icon (version_id, size, path) VALUES ($1, $2::icon_size, $3)")
            .bind::<Integer, _>(db.version_id)
            .bind::<Text, _>(size)
            .bind::<Text, _>(&path)
            .execute(conn)?;
        write_atomic(&local(&path), png)?;
    }
    sql_query(
        "INSERT INTO buildmanifest (build_id, dependencies, conf_dependencies, conflicts, conf_conflicts, conf_privilege, conf_resource)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (build_id) DO UPDATE SET dependencies = excluded.dependencies,
             conf_dependencies = excluded.conf_dependencies, conflicts = excluded.conflicts,
             conf_conflicts = excluded.conf_conflicts, conf_privilege = excluded.conf_privilege,
             conf_resource = excluded.conf_resource",
    )
    .bind::<Integer, _>(id)
    .bind::<Nullable<Text>, _>(spk.get("install_dep_packages"))
    .bind::<Nullable<Text>, _>(spk.conf_dependencies.as_deref())
    .bind::<Nullable<Text>, _>(spk.get("install_conflict_packages"))
    .bind::<Nullable<Text>, _>(spk.conf_conflicts.as_deref())
    .bind::<Nullable<Text>, _>(spk.conf_privilege.as_deref())
    .bind::<Nullable<Text>, _>(spk.conf_resource.as_deref())
    .execute(conn)?;
    Ok(())
}

fn version_metadata(spk: &Spk) -> impl PartialEq + use<> {
    let fields = [
        "version",
        "report_url",
        "distributor",
        "distributor_url",
        "maintainer",
        "maintainer_url",
    ]
    .map(|k| spk.get(k).map(str::to_string));
    (
        fields,
        spk.license.clone(),
        kernel::localized(&spk.info, "displayname", true),
    )
}

/// What to delete. Everything below it goes too, including files.
#[derive(Clone, Copy)]
pub enum Delete {
    Package(i32),
    Version(i32),
    Build(i32),
}

pub async fn delete(data: web::Data<AppData>, what: Delete) -> Result<usize> {
    #[derive(QueryableByName)]
    struct Name {
        #[diesel(sql_type = Text)]
        name: String,
    }
    #[derive(QueryableByName)]
    struct File {
        #[diesel(sql_type = Text)]
        path: String,
        #[diesel(sql_type = Bool)]
        remote: bool,
    }
    let (builds, id) = match what {
        Delete::Package(id) => (
            "SELECT b.id FROM build b JOIN version v ON v.id = b.version_id WHERE v.package_id = $1",
            id,
        ),
        Delete::Version(id) => ("SELECT id FROM build WHERE version_id = $1", id),
        Delete::Build(id) => ("SELECT $1::int", id),
    };
    let (rows, files, directory) = db(&data, move |conn| {
        conn.transaction(|conn| {
            let files: Vec<File> = sql_query(format!(
                "SELECT path, storage = 'remote' AS remote FROM build WHERE id IN ({builds}) AND path IS NOT NULL"
            ))
            .bind::<Integer, _>(id)
            .load(conn)?;
            let directory: Option<Name> = match what {
                Delete::Package(_) => Some("SELECT name::text FROM package WHERE id = $1"),
                Delete::Version(_) => Some(
                    "SELECT p.name || '/' || v.version AS name FROM version v JOIN package p ON p.id = v.package_id WHERE v.id = $1",
                ),
                Delete::Build(_) => None,
            }
            .map(|q| sql_query(q).bind::<Integer, _>(id).get_result(conn).optional())
            .transpose()?
            .flatten();

            let mut run = |sql: String| sql_query(sql).bind::<Integer, _>(id).execute(conn);
            for table in ["build_architecture", "build_description", "buildmanifest"] {
                run(format!("DELETE FROM {table} WHERE build_id IN ({builds})"))?;
            }
            // download statistics outlive builds and versions, not packages
            let mut rows = match what {
                Delete::Build(_) => run("DELETE FROM build WHERE id = $1".into())?,
                _ => run(format!("DELETE FROM build WHERE id IN ({builds})"))?,
            };
            if !matches!(what, Delete::Build(_)) {
                let versions = match what {
                    Delete::Package(_) => "SELECT id FROM version WHERE package_id = $1",
                    _ => "SELECT $1::int",
                };
                for table in ["icon", "displayname", "version_service_dependency"] {
                    run(format!("DELETE FROM {table} WHERE version_id IN ({versions})"))?;
                }
                rows += run(format!("DELETE FROM version WHERE id IN ({versions})"))?;
            }
            if let Delete::Package(_) = what {
                for table in ["screenshot", "package_user_maintainer", "download_stat"] {
                    run(format!("DELETE FROM {table} WHERE package_id = $1"))?;
                }
                rows += run("DELETE FROM package WHERE id = $1".into())?;
            }
            anyhow::Ok((rows, files, directory))
        })
    })
    .await?;
    data.cache.clear();

    // the database no longer refers to these, so failures are only logged
    let mut remote = Vec::new();
    for file in files {
        if file.remote
            && let Err(e) = filestorage::delete(&file.path).await
        {
            warn!("could not delete {} from object storage: {e:?}", file.path);
        }
        let _ = std::fs::remove_file(sidecar_path(&file.path));
        let _ = std::fs::remove_file(local(&file.path));
        if file.remote {
            remote.push(file.path);
        }
    }
    cdn::purge(remote);
    // names come from the database: never let an odd one escape its directory
    let safe = |name: &str| name.split('/').all(spk::is_valid_package_name);
    if let Some(directory) = directory.filter(|d| safe(&d.name)) {
        let _ = web::block(move || std::fs::remove_dir_all(local(&directory.name))).await;
    }
    Ok(rows)
}
