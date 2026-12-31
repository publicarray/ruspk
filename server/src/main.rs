#[macro_use]
extern crate log;
use actix_web::dev::{Service as _, fn_service};
use actix_web::http::KeepAlive;
use actix_web::web::Data;
use anyhow::Context;
use env_logger::Env;
use lazy_static::lazy_static;
#[macro_use]
extern crate diesel;
extern crate serde;
extern crate serde_json;
#[macro_use]
extern crate serde_derive;
extern crate chrono;

extern crate regex;

extern crate sequoia_openpgp as openpgp;
use actix_cors::Cors;
use actix_files as fs;
use actix_web::{App, HttpServer, guard, middleware, web};
use actix_web_httpauth::middleware::HttpAuthentication;
use openpgp::Cert;
use openpgp::{parse::Parse, serialize::SerializeInto};
use rustls::{Certificate, PrivateKey, ServerConfig};
use rustls_pemfile::{certs, ec_private_keys, pkcs8_private_keys, rsa_private_keys};
mod claims;

use diesel::r2d2::{self, ConnectionManager};
use std::time::Duration;

use crate::api::{account, architecture, auth, build, firmware, package, screenshot, service, user, version};

pub mod admin;
pub mod api;
pub mod builds;
pub mod cache;
pub mod catalog;
pub mod cdn;
pub mod cli;
pub mod filestorage;
pub mod headers;
pub mod ingest;
pub mod kernel;
pub mod mail;
pub mod migrate;
pub mod models;
pub mod password;
pub mod ratelimit;
pub mod spk;
pub mod two_factor;
pub mod ui;
pub mod upload;
pub mod utils;

#[cfg(feature = "sqlite")]
#[path = "schemas/sqlite/schema.rs"]
pub mod schema;
#[cfg(feature = "mysql")]
#[path = "schemas/mysql/schema.rs"]
pub mod schema;
#[cfg(feature = "postgres")]
#[path = "schemas/postgres/schema.rs"]
pub mod schema;

#[cfg(feature = "sqlite")]
type Connection = diesel::sqlite::SqliteConnection;
#[cfg(feature = "mysql")]
type Connection = diesel::mysql::MysqlConnection;
#[cfg(feature = "postgres")]
type Connection = diesel::pg::PgConnection;

#[cfg(feature = "sqlite")]
type DbId = i64;
#[cfg(feature = "mysql")]
type DbId = u64; //Unsigned<Bigint>
#[cfg(feature = "postgres")]
type DbId = i32; //Int4

//mysql(Integer),postgres(Int4),sqlite(Integer) = i32
#[cfg(feature = "sqlite")]
type Dbu32 = i32;
#[cfg(feature = "mysql")]
type Dbu32 = u32;
#[cfg(feature = "postgres")]
type Dbu32 = i32; //Int4

type DbPool = r2d2::Pool<ConnectionManager<Connection>>;
type DbConn = diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<Connection>>;

lazy_static! {
    #[derive(Copy, Clone, Debug)]
    pub static ref URL: String = std::env::var("URL").unwrap_or_else(|_| "https://packages.synocommunity.com".to_string()).trim_end_matches('/').to_string();

    #[derive(Copy, Clone, Debug)]
    pub static ref CACHE_TTL: String = std::env::var("CACHE_TTL").unwrap_or_else(|_| "1800".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref CACHE_SIZE_MB: String = std::env::var("CACHE_SIZE_MB").unwrap_or_else(|_| "256".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_TYPE: String = std::env::var("STORAGE_TYPE").unwrap_or_else(|_| "filesystem".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_PATH: String = std::env::var("STORAGE_PATH").unwrap_or_else(|_| "packages".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_S3_API: String = std::env::var("STORAGE_S3_API").unwrap_or_else(|_| "https://s3.amazonaws.com".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_S3_ID: String = std::env::var("STORAGE_S3_ID").unwrap_or_else(|_| "".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_S3_SECRET_KEY: String = std::env::var("STORAGE_S3_SECRET_KEY").unwrap_or_else(|_| "".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_S3_REGION: String = std::env::var("STORAGE_S3_REGION").unwrap_or_else(|_| "auto".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref STORAGE_S3_BUCKET: String = std::env::var("STORAGE_S3_BUCKET").unwrap_or_else(|_| "".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref PGP_KEY_PATH: String = std::env::var("PGP_KEY_PATH").unwrap_or_else(|_| "pgpkey.pem".to_string());

    #[derive(Copy, Clone, Debug)]
    pub static ref GNUPG_TIMESTAMP_URL: String = std::env::var("GNUPG_TIMESTAMP_URL").unwrap_or_else(|_| "https://timestamp.synology.com/timestamp.php".to_string());
}

pub struct AppData {
    pool: DbPool,
    cache: cache::Cache,
    keyring: Option<String>,
    limiter: ratelimit::RateLimiter,
}

#[actix_rt::main]
async fn main() -> std::io::Result<()> {
    dotenv::dotenv().ok();
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();
    lazy_static::initialize(&CACHE_TTL);
    lazy_static::initialize(&URL);
    lazy_static::initialize(&PGP_KEY_PATH);
    lazy_static::initialize(&GNUPG_TIMESTAMP_URL);
    trace!("CACHE_TTL:{}", *CACHE_TTL);
    let db_url = std::env::var("DATABASE_URL").expect("missing DATABASE_URL");
    let listen_addr = std::env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1".to_string());
    let listen_port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    let tls_key = std::env::var("TLS_KEY").unwrap_or_else(|_| "server/key.pem".to_string());
    let tls_cert = std::env::var("TLS_CERT").unwrap_or_else(|_| "server/cert.pem".to_string());

    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => {}
        Some("ingest-logs") => {
            use diesel::Connection as _;
            let mut conn = Connection::establish(&db_url).map_err(std::io::Error::other)?;
            return ingest::run(&mut conn, args.next())
                .await
                .map_err(|e| std::io::Error::other(format!("{e:#}")));
        }
        Some("migrate") => {
            use diesel::Connection as _;
            let mut conn = Connection::establish(&db_url).map_err(std::io::Error::other)?;
            return migrate::run(&mut conn).map_err(|e| std::io::Error::other(format!("{e:#}")));
        }
        Some(command @ ("create-admin" | "create-user")) => {
            use diesel::Connection as _;
            let mut conn = Connection::establish(&db_url).map_err(std::io::Error::other)?;
            let is_admin = command == "create-admin";
            if let Err(e) = cli::create_user(&mut conn, args, is_admin) {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some("disable-2fa") => {
            use diesel::Connection as _;
            let mut conn = Connection::establish(&db_url).map_err(std::io::Error::other)?;
            if let Err(e) = cli::disable_two_factor(&mut conn, args) {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some(other) => {
            eprintln!("Unknown command: {other}\n{}", cli::USAGE);
            std::process::exit(2);
        }
    }

    two_factor::check_settings();
    let manager = ConnectionManager::<Connection>::new(db_url);
    let pool = r2d2::Pool::builder()
        .build(manager)
        .expect("Failed to create database connection pool.");
    match pool.get() {
        Ok(mut conn) => migrate::check(&mut conn),
        Err(e) => error!("Could not check the database revision: {e}"),
    }
    let mut tls_config: Option<rustls::ServerConfig> = None;
    if std::path::Path::new(&tls_key).exists() {
        tls_config = Some(load_rustls_config(&tls_key, &tls_cert));
    }

    let bind = format!("{}:{}", listen_addr, listen_port);
    info!("Starting server at: {}", &bind);

    // OpenPGP
    //let mut tsk:Option<Cert> = None;
    let mut pgp_key: Option<String> = None;
    // if file at &PGP_KEY_PATH exists
    if std::path::Path::new(&*PGP_KEY_PATH).exists() {
        let temp_tsk = Cert::from_file(&*PGP_KEY_PATH)
            .context("Failed to read signing key")
            .unwrap();
        let temp_key = String::from_utf8(temp_tsk.armored().to_vec().unwrap()).unwrap();
        debug!("Key: {}", temp_key);
        info!("Loaded Key: {}", temp_tsk.fingerprint());
        //tsk = Some(temp_tsk);
        pgp_key = Some(temp_key);
    } else {
        info!(
            "No signing key file found at '{}'. SPK Signing is disabled!",
            &*PGP_KEY_PATH
        );
    }

    let data = Data::new(AppData {
        pool,
        cache: cache::Cache::new(
            Duration::from_secs(utils::str_to_u64(&CACHE_TTL)),
            (utils::str_to_u64(&CACHE_SIZE_MB) as usize).saturating_mul(1024 * 1024),
        ),
        keyring: pgp_key,
        limiter: ratelimit::RateLimiter::default(),
    });
    // Start HTTP server
    let server = HttpServer::new(move || {
        let cors = Cors::default()
            // .allowed_origin("https://localhost:3000")
            .allow_any_origin()
            .allow_any_header()
            .send_wildcard()
            .allowed_methods(vec!["GET", "POST", "DELETE", "PUT"])
            .max_age(3600);
        let auth = HttpAuthentication::bearer(auth::validator);
        App::new()
            .wrap(middleware::NormalizePath::trim())
            //.wrap(middleware::NormalizePath::new(middleware::TrailingSlash::Always))
            // .wrap(middleware::DefaultHeaders::new().header("X-Version", "0.2"))
            .wrap(cors)
            // set up DB pool to be used with web::Data<Pool> extractor
            .app_data(data.clone())
            .wrap_fn(|req, service| {
                let response = service.call(req);
                async {
                    let mut response = response.await?;
                    headers::add(&mut response);
                    Ok(response)
                }
            })
            .wrap(middleware::Logger::default())
            // devices poll "/nas", or "/" when the repository has its own hostname
            .service(
                web::resource("/")
                    .guard(guard::fn_guard(|ctx| {
                        ui::is_home(&ctx.head().method, ctx.head().uri.query().unwrap_or_default())
                    }))
                    .route(web::route().to(ui::home)),
            )
            .service(
                web::resource(["/nas", "/"])
                    .route(web::get().to(catalog::catalog))
                    .route(web::post().to(catalog::catalog)),
            )
            // publishing with spksrc, authenticated with an API key
            .service(
                web::resource(["/api/packages", "/packages"])
                    .guard(guard::Post())
                    .app_data(web::PayloadConfig::new(upload::MAX_UPLOAD))
                    .route(web::post().to(upload::post)),
            )
            .service(auth::login)
            .service(account::settings)
            .service(account::request_reset)
            .service(account::reset)
            .service(account::register)
            .service(account::request_confirmation)
            .service(account::confirm)
            // home /packages
            .service(package::get_all)
            // home /package detail view
            .service(package::get)
            .service(package::get_architectures)
            .service(version::get_all)
            .service(build::get_all)
            // admin api
            .service(
                web::scope("/api")
                    .wrap(auth)
                    .service(auth::profile)
                    .service(api::admin::dashboard)
                    .service(api::admin::downloads)
                    .service(api::admin::get_all)
                    .service(api::admin::get)
                    .service(auth::generate_api_key)
                    .service(account::change_password)
                    .service(api::two_factor::setup)
                    .service(api::two_factor::enable)
                    .service(api::two_factor::disable)
                    .service(api::two_factor::renew_recovery)
                    .service(user::get_all)
                    .service(user::get_names)
                    .service(user::get_roles)
                    .service(user::put)
                    .service(user::set_active)
                    .service(user::delete)
                    .service(user::delete_id)
                    .service(build::delete)
                    .service(build::active)
                    .service(build::run_action)
                    .service(build::delete_id)
                    .service(architecture::post)
                    .service(architecture::delete)
                    .service(architecture::get_all)
                    .service(firmware::post)
                    .service(firmware::get_all)
                    .service(service::post)
                    .service(version::delete)
                    .service(version::delete_id)
                    .service(screenshot::get_all)
                    .service(
                        web::resource("/screenshot")
                            .guard(guard::Post())
                            .app_data(web::PayloadConfig::new(screenshot::MAX_SIZE))
                            .route(web::post().to(screenshot::post)),
                    )
                    .service(screenshot::delete)
                    .service(screenshot::delete_id)
                    .service(package::post)
                    .service(package::put)
                    .service(package::delete)
                    .service(package::delete_id),
            )
            .service(fs::Files::new("/nas", &*STORAGE_PATH))
            // packages, or else the web UI
            .service(fs::Files::new("/", &*STORAGE_PATH).default_handler(fn_service(ui::serve)))
    });

    if let Some(tls_config) = tls_config {
        info!("TLS=Enabled");
        server
            .bind_rustls(&bind, tls_config)?
            .keep_alive(KeepAlive::Os)
            .run()
            .await
    } else {
        server.bind(&bind)?.keep_alive(KeepAlive::Os).run().await
    }
}

use std::fs::File;
use std::io::BufReader;
fn load_rustls_config(key: &String, cert: &String) -> rustls::ServerConfig {
    // init server config builder with safe defaults
    let config = ServerConfig::builder().with_safe_defaults().with_no_client_auth();

    // load TLS key/cert files
    let cert_file = &mut BufReader::new(File::open(cert).unwrap());
    let key_file = &mut BufReader::new(File::open(key).unwrap());

    // convert files to key/cert objects
    let cert_chain = certs(cert_file).unwrap().into_iter().map(Certificate).collect();
    let mut keys: Vec<PrivateKey> = ec_private_keys(key_file).unwrap().into_iter().map(PrivateKey).collect();
    if keys.is_empty() {
        keys = pkcs8_private_keys(key_file)
            .unwrap()
            .into_iter()
            .map(PrivateKey)
            .collect();
    }
    if keys.is_empty() {
        keys = rsa_private_keys(key_file)
            .unwrap()
            .into_iter()
            .map(PrivateKey)
            .collect();
    }
    // exit if no keys could be parsed
    if keys.is_empty() {
        eprintln!("TLS: Could not locate private keys. {}", key);
        std::process::exit(1);
    }

    config.with_single_cert(cert_chain, keys.remove(0)).unwrap()
}
