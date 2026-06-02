use crate::models::*;
use actix_web::{error, web, Error, HttpRequest, HttpResponse, Responder};

use crate::synopackagelist::*;
use crate::{AppData, CacheValue, Db64, Db8, DbConn, DbId, CACHE_TTL};
use anyhow::Result;
use diesel::{self, prelude::*};
use std::sync::Arc;
use std::time::Instant;

use crate::utils;

pub async fn index(req: HttpRequest) -> impl Responder {
    let name = req.match_info().get("name").unwrap_or("World");
    format!("Hello {}!", &name)
}

#[derive(Serialize, Deserialize)]
pub struct SynoRequest {
    arch: String,                           // apollolake
    build: Db64,                            // 24922
    language: String,                       // enu
    major: Option<Db8>,                     // 6 (optional; auto-detected from firmware when absent)
    micro: Option<Db8>,                     // 2
    minor: Option<Db8>,                     // 2
    nano: Option<Db8>,                      // 4
    package_update_channel: Option<String>, // beta/stable
    timezone: Option<String>,               // London
    unique: Option<String>,                 // synology_apollolake_418play
}

pub async fn syno(data: web::Data<AppData>, synorequest: web::Query<SynoRequest>) -> Result<HttpResponse, Error> {
    let now = Instant::now();
    let micro = synorequest.micro.unwrap_or(0);
    let minor = synorequest.minor.unwrap_or(0);

    // Cache key uses Option<major> directly: None and Some(6) produce different keys,
    // so major-absent and major=6 requests are cached independently.
    let cache_r = &data.cache_r;
    let key = format!(
        "{}{}{}{:?}{:?}{}{}",
        &synorequest.language,
        &synorequest.arch,
        synorequest.build,
        &synorequest.package_update_channel,
        synorequest.major,
        micro,
        minor
    );

    if let Some(value) = cache_r.get_one(&key) {
        trace!("HIT {}ms", now.elapsed().as_millis());
        debug!(
            "cache age {}, use cache?{}",
            value.insert_time.elapsed().as_secs(),
            value.insert_time.elapsed().as_secs() < utils::str_to_u64(&CACHE_TTL)
        );
        if value.insert_time.elapsed().as_secs() < utils::str_to_u64(&CACHE_TTL) {
            let response = (*value.http_response).clone();
            return Ok(HttpResponse::Ok()
                .content_type("application/json")
                .body(response));
        }
    }

    // Single pool checkout: major lookup (if needed) + main query share one connection.
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let keyring = data.keyring.clone();
    let build_i32 = synorequest.build as i32;
    let response = web::block(move || {
        let major: Db8 = match synorequest.major {
            Some(m) => m,
            None => DbFirmware::major_from_build(&mut conn, build_i32)
                .ok_or_else(|| anyhow::anyhow!("unknown firmware build"))?,
        };
        get_packages_for_device_lang(
            &mut conn,
            keyring.as_deref(),
            &synorequest.language,
            &synorequest.arch,
            synorequest.build,
            &synorequest.package_update_channel,
            major,
            micro,
            minor,
        )
    })
    .await;
    trace!("MISS {}ms", now.elapsed().as_millis());
    match response {
        Ok(packages) => {
            let packages = packages.map_err(|e| {
                debug!("{}", e);
                error::ErrorInternalServerError(e)
            })?;

            let http_response = serde_json::to_string(&packages).unwrap();
            let value = CacheValue {
                http_response: Arc::new(http_response),
                insert_time: Arc::new(Instant::now()),
            };
            let cache_w_arc = Arc::clone(&data.cache_w);
            let mut cache_w = cache_w_arc.lock().unwrap();
            if cache_r.get(&key).map(|rs| rs.len()).is_none() {
                cache_w.insert(key, value);
            } else {
                cache_w.update(key, value);
            }
            cache_w.refresh();
            Ok(HttpResponse::Ok().json(&packages))
        }
        Err(err) => {
            error!("{:?}", err);
            Err(error::ErrorInternalServerError(err))
        }
    }
}

/// Records a download and redirects to the file.
/// Mirrors spkrepo's /nas/download/<architecture_id>/<firmware_build>/<build_id>.
pub async fn download(
    req: HttpRequest,
    data: web::Data<AppData>,
    path: web::Path<(DbId, i32, DbId)>,
) -> Result<HttpResponse, Error> {
    let (architecture_id, firmware_build, build_id) = path.into_inner();

    let ip = req
        .connection_info()
        .realip_remote_addr()
        .unwrap_or("unknown")
        .to_owned();
    let user_agent = req
        .headers()
        .get("User-Agent")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_owned());

    let mut conn = data.pool.get().expect("couldn't get db connection from pool");

    let build = web::block(move || {
        use crate::schema::build;
        use diesel::prelude::*;
        let b = build::table
            .find(build_id)
            .select((build::id, build::active, build::path))
            .first::<(DbId, bool, Option<String>)>(&mut conn)?;

        // Verify build is active
        if !b.1 {
            return Err(diesel::result::Error::NotFound);
        }
        let path = b.2.ok_or(diesel::result::Error::NotFound)?;

        // Record the download
        DbDownload::create(
            &mut conn,
            build_id,
            architecture_id,
            firmware_build,
            &ip,
            user_agent.as_deref(),
        )?;

        Ok(path)
    })
    .await
    .map_err(|e| error::ErrorInternalServerError(e))?
    .map_err(|e: diesel::result::Error| match e {
        diesel::result::Error::NotFound => error::ErrorNotFound("build not found or inactive"),
        _ => error::ErrorInternalServerError(e),
    })?;

    let redirect_url = format!("{}/{}", *crate::URL, build);
    Ok(HttpResponse::Found()
        .append_header(("Location", redirect_url))
        .finish())
}

fn get_package(conn: &mut DbConn) -> Result<Vec<DbPackage>> {
    use crate::schema::package;
    let p = package::table
        .load::<DbPackage>(conn)
        .expect("Error loading package from DB");
    Ok(p)
}

pub async fn list_packages(data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || get_package(&mut conn))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;
    Ok(HttpResponse::Ok().json(response))
}

fn get_version(conn: &mut DbConn, num: DbId) -> Result<Vec<DbVersion>> {
    use crate::schema::version::dsl::*;
    let v = version
        .filter(package_id.eq(num))
        .load(conn)
        .expect("Error loading version from DB");
    Ok(v)
}

pub async fn get_package_version(data: web::Data<AppData>, id: web::Path<DbId>) -> Result<HttpResponse, HttpResponse> {
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || get_version(&mut conn, *id))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;
    if response.is_empty() {
        return Err(HttpResponse::NotFound().finish());
    }
    Ok(HttpResponse::Ok().json(response))
}
