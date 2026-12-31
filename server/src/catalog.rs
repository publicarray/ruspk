//! The package list polled by DSM/SRM devices.

use crate::kernel::{DSM7_BUILD, DSM51_BUILD, arch_from_syno, quick_flags};
use crate::{AppData, DbConn, URL};
use actix_web::http::header;
use actix_web::{HttpRequest, HttpResponse, web};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, BigInt, Bool, Integer, Nullable, Text};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use std::collections::HashMap;

/// Characters spkrepo leaves alone in paths; notably `[` and `]` are escaped.
const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'/')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b':')
    .remove(b';')
    .remove(b'=')
    .remove(b'@');

/// One row per package: the newest compatible version and, within it, the
/// build for the newest firmware. Everything the response needs is collected
/// here so that a request costs one round trip however many packages match.
///
/// Compatibility has to be checked *before* picking the newest version. Doing
/// it afterwards hides packages whose latest version skips this device.
const CATALOG: &str = r#"
WITH best AS MATERIALIZED (
    SELECT DISTINCT ON (v.package_id) b.id AS build_id
    FROM build_architecture ba
    JOIN build b ON b.id = ba.build_id
    JOIN version v ON v.id = b.version_id
    JOIN firmware fmin ON fmin.id = b.firmware_min_id
    LEFT JOIN firmware fmax ON fmax.id = b.firmware_max_id
    -- the arrays are resolved once, up front, and use the indexes
    WHERE ba.architecture_id = ANY(ARRAY(SELECT id FROM architecture WHERE code IN ($1, 'noarch')))
      AND b.firmware_min_id = ANY(ARRAY(
          SELECT id FROM firmware WHERE build <= $2 AND (version LIKE $4 || '.%' OR ($4 < 6 AND version LIKE '3.%'))))
      AND b.active
      AND (b.firmware_max_id IS NULL OR fmax.build >= $2)
      AND ($3 OR COALESCE(v.report_url, '') = '')
      -- DSM 4 and 5 also run packages without native code made for DSM 3
      AND (fmin.version LIKE $4 || '.%'
           OR ba.architecture_id = (SELECT id FROM architecture WHERE code = 'noarch'))
    ORDER BY v.package_id, v.version DESC, fmin.build DESC, b.id DESC
)
SELECT p.name AS package,
       v.upstream_version || '-' || v.version AS version,
       COALESCE(dn.displayname, dn_enu.displayname) AS dname,
       COALESCE(d.description, d_enu.description) AS "desc",
       b.path, b.md5, b.size, b.changelog, b.install_wizard, b.upgrade_wizard, b.startable,
       v.license IS NOT NULL AS has_license,
       v.report_url, v.distributor, v.distributor_url, v.maintainer, v.maintainer_url,
       bm.dependencies AS deppkgs, bm.conflicts AS conflictpkgs,
       COALESCE(dc.download_count, 0)::bigint AS download_count,
       COALESCE(dc.recent_download_count, 0)::bigint AS recent_download_count,
       ARRAY(SELECT i.path::text FROM icon i WHERE i.version_id = v.id ORDER BY i.size) AS thumbnail,
       (SELECT i.path::text FROM icon i WHERE i.version_id = v.id AND i.size = '256') AS retina,
       ARRAY(SELECT s.path::text FROM screenshot s WHERE s.package_id = p.id ORDER BY s.id) AS snapshot
FROM best
JOIN build b ON b.id = best.build_id
JOIN version v ON v.id = b.version_id
JOIN package p ON p.id = v.package_id
LEFT JOIN language l ON l.code = $5
LEFT JOIN language enu ON enu.code = 'enu'
LEFT JOIN displayname dn ON dn.version_id = v.id AND dn.language_id = l.id
LEFT JOIN displayname dn_enu ON dn_enu.version_id = v.id AND dn_enu.language_id = enu.id
LEFT JOIN build_description d ON d.build_id = b.id AND d.language_id = l.id
LEFT JOIN build_description d_enu ON d_enu.build_id = b.id AND d_enu.language_id = enu.id
LEFT JOIN buildmanifest bm ON bm.build_id = b.id
LEFT JOIN package_download_counts dc ON dc.package_id = p.id
ORDER BY p.name
"#;

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = Text)]
    package: String,
    #[diesel(sql_type = Text)]
    version: String,
    #[diesel(sql_type = Nullable<Text>)]
    dname: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    desc: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    path: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    md5: Option<String>,
    #[diesel(sql_type = Nullable<Integer>)]
    size: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    changelog: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    install_wizard: Option<bool>,
    #[diesel(sql_type = Nullable<Bool>)]
    upgrade_wizard: Option<bool>,
    #[diesel(sql_type = Nullable<Bool>)]
    startable: Option<bool>,
    #[diesel(sql_type = Bool)]
    has_license: bool,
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
    deppkgs: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    conflictpkgs: Option<String>,
    #[diesel(sql_type = BigInt)]
    download_count: i64,
    #[diesel(sql_type = BigInt)]
    recent_download_count: i64,
    #[diesel(sql_type = Array<Text>)]
    thumbnail: Vec<String>,
    #[diesel(sql_type = Nullable<Text>)]
    retina: Option<String>,
    #[diesel(sql_type = Array<Text>)]
    snapshot: Vec<String>,
}

fn is_empty(value: &Option<String>) -> bool {
    value.as_deref().unwrap_or_default().is_empty()
}

#[derive(Serialize)]
struct Package {
    package: String,
    version: String,
    dname: Option<String>,
    desc: Option<String>,
    link: String,
    thumbnail: Vec<String>,
    qinst: bool,
    qupgrade: bool,
    qstart: bool,
    deppkgs: Option<String>,
    conflictpkgs: Option<String>,
    download_count: i64,
    recent_download_count: i64,
    snapshot: Vec<String>,
    #[serde(skip_serializing_if = "is_empty")]
    report_url: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    beta: bool,
    #[serde(skip_serializing_if = "is_empty")]
    changelog: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    distributor: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    distributor_url: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    maintainer: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    maintainer_url: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    md5: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail_retina: Option<[String; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    startable: Option<&'static str>,
}

/// A path as it is escaped in links
pub fn file_path(path: &str) -> String {
    utf8_percent_encode(path, PATH).to_string()
}

fn file_url(path: &str) -> String {
    format!("{}/{}", *URL, file_path(path))
}

impl Row {
    fn into_package(self, q: &Query) -> Package {
        let (qinst, qupgrade, qstart) = quick_flags(
            self.has_license,
            self.install_wizard,
            self.upgrade_wizard,
            self.startable,
        );
        Package {
            package: self.package,
            version: self.version,
            dname: self.dname,
            desc: self.desc,
            // download statistics read the device back from these parameters
            link: format!(
                "{}?arch={}&build={}",
                file_url(self.path.as_deref().unwrap_or_default()),
                q.arch,
                q.build
            ),
            thumbnail: self.thumbnail.iter().map(|p| file_url(p)).collect(),
            qinst,
            qupgrade,
            qstart,
            deppkgs: self.deppkgs,
            conflictpkgs: self.conflictpkgs,
            download_count: self.download_count,
            recent_download_count: self.recent_download_count,
            snapshot: self.snapshot.iter().map(|p| file_url(p)).collect(),
            beta: !is_empty(&self.report_url),
            report_url: self.report_url,
            changelog: self.changelog,
            distributor: self.distributor,
            distributor_url: self.distributor_url,
            maintainer: self.maintainer,
            maintainer_url: self.maintainer_url,
            md5: self.md5,
            size: self.size.filter(|s| *s != 0),
            thumbnail_retina: self.retina.map(|p| [file_url(&p), file_url(&p)]),
            startable: self.startable.map(|s| if s { "yes" } else { "no" }),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Query {
    arch: String,
    build: i32,
    language: String,
    major: Option<i32>,
    beta: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum QueryError {
    Missing,
    Invalid,
}

impl Query {
    /// Read parameters from the query string and, for POST, the form body.
    fn parse(query: &str, body: &[u8]) -> Result<Query, QueryError> {
        let mut values: HashMap<String, String> = HashMap::new();
        for source in [query.as_bytes(), body] {
            for (k, v) in form_urlencoded::parse(source) {
                values.entry(k.into_owned()).or_insert_with(|| v.into_owned());
            }
        }
        let get = |key: &str| values.get(key).ok_or(QueryError::Missing);
        let (arch, build, language) = (get("arch")?, get("build")?, get("language")?);
        let number = |v: &String| v.trim().parse::<i32>().map_err(|_| QueryError::Invalid);
        let build = number(build)?;
        Ok(Query {
            arch: arch_from_syno(arch).to_string(),
            build,
            language: language.clone(),
            major: values.get("major").map(number).transpose()?,
            beta: build < DSM7_BUILD && values.get("package_update_channel").is_some_and(|c| c == "beta"),
        })
    }

    fn cache_key(&self) -> String {
        // arch and language come first and are checked against the database
        // before anything is stored, so keys cannot collide
        format!(
            "nas|{}|{}|{}|{:?}|{}",
            self.arch, self.language, self.build, self.major, self.beta
        )
    }
}

#[derive(QueryableByName)]
struct Lookup {
    #[diesel(sql_type = Bool)]
    known: bool,
    #[diesel(sql_type = Nullable<Text>)]
    firmware: Option<String>,
}

/// `Ok(None)` means the device sent an unknown language, arch or firmware.
fn load(conn: &mut DbConn, q: &Query, keyring: Option<&str>) -> anyhow::Result<Option<Vec<u8>>> {
    let lookup: Lookup = sql_query(
        "SELECT EXISTS (SELECT 1 FROM language WHERE code = $1)
            AND EXISTS (SELECT 1 FROM architecture WHERE code = $2) AS known,
         (SELECT version::text FROM firmware WHERE build <= $3 AND type = 'dsm' ORDER BY build DESC LIMIT 1) AS firmware",
    )
    .bind::<Text, _>(&q.language)
    .bind::<Text, _>(&q.arch)
    .bind::<Integer, _>(q.build)
    .get_result(conn)?;
    let detected = lookup.firmware.and_then(|v| v.split('.').next()?.parse().ok());
    let Some(major) = q.major.or(detected).filter(|_| lookup.known) else {
        return Ok(None);
    };

    let rows: Vec<Row> = sql_query(CATALOG)
        .bind::<Text, _>(&q.arch)
        .bind::<Integer, _>(q.build)
        .bind::<Bool, _>(q.beta)
        .bind::<Integer, _>(major)
        .bind::<Text, _>(&q.language)
        .load(conn)?;
    let packages: Vec<Package> = rows.into_iter().map(|r| r.into_package(q)).collect();

    #[derive(Serialize)]
    struct Envelope {
        packages: Vec<Package>,
        #[serde(skip_serializing_if = "Option::is_none")]
        keyrings: Option<Vec<String>>,
    }
    Ok(Some(if q.build < DSM51_BUILD {
        serde_json::to_vec(&packages)?
    } else {
        let keyrings = (q.build < DSM7_BUILD).then(|| keyring.iter().map(|k| k.trim().to_string()).collect());
        serde_json::to_vec(&Envelope { packages, keyrings })?
    }))
}

pub async fn catalog(req: HttpRequest, body: web::Bytes, data: web::Data<AppData>) -> actix_web::Result<HttpResponse> {
    let query = match Query::parse(req.query_string(), &body) {
        Ok(query) => query,
        Err(QueryError::Invalid) => return Ok(HttpResponse::UnprocessableEntity().finish()),
        Err(QueryError::Missing) => {
            // people opening the repository URL in a browser
            let html = req
                .headers()
                .get(header::ACCEPT)
                .and_then(|a| a.to_str().ok())
                .is_some_and(|a| a.contains("html"));
            return Ok(match std::env::var("FRONTEND_URL") {
                Ok(url) if html => HttpResponse::Found().append_header((header::LOCATION, url)).finish(),
                _ => HttpResponse::BadRequest().finish(),
            });
        }
    };

    let key = query.cache_key();
    let body = match data.cache.get(&key) {
        Some(body) => body,
        None => {
            let shared = data.clone();
            let generation = data.cache.generation();
            let result = web::block(move || {
                let mut conn = shared.pool.get()?;
                load(&mut conn, &query, shared.keyring.as_deref())
            })
            .await?;
            match result {
                Ok(Some(body)) => {
                    let body = web::Bytes::from(body);
                    data.cache.insert(generation, key, body.clone());
                    body
                }
                Ok(None) => return Ok(HttpResponse::UnprocessableEntity().finish()),
                Err(e) => {
                    error!("catalog: {e:?}");
                    return Ok(HttpResponse::InternalServerError().finish());
                }
            }
        }
    };
    Ok(HttpResponse::Ok().content_type("application/json").body(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_and_form() {
        let q = Query::parse(
            "arch=88f6281&build=25556",
            b"language=enu&build=1&package_update_channel=beta",
        )
        .unwrap();
        let expected = Query {
            arch: "88f628x".into(),
            build: 25556,
            language: "enu".into(),
            major: None,
            beta: true,
        };
        assert_eq!(q, expected);
    }

    #[test]
    fn dsm7_never_gets_beta_packages() {
        let q = Query::parse(
            "arch=x&build=40000&language=enu&major=7&package_update_channel=beta",
            b"",
        )
        .unwrap();
        assert!(!q.beta);
        assert_eq!(q.major, Some(7));
    }

    #[test]
    fn rejects_bad_parameters() {
        assert_eq!(Query::parse("arch=x&build=1", b""), Err(QueryError::Missing));
        assert_eq!(
            Query::parse("arch=x&build=a&language=enu", b""),
            Err(QueryError::Invalid)
        );
        assert_eq!(
            Query::parse("arch=x&build=1&language=enu&major=b", b""),
            Err(QueryError::Invalid)
        );
    }

    #[test]
    fn escapes_paths_like_spkrepo() {
        assert!(file_url("a/1/a.v1.f1[x-y].spk").ends_with("/a/1/a.v1.f1%5Bx-y%5D.spk"));
    }
}
