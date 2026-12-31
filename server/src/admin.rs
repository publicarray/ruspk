//! Queries behind the admin pages: lists, details, dashboard and download charts.
//!
//! PostgreSQL builds the JSON. Every query has the same parameters: $1 is the
//! maintainer to limit it to (NULL for everything), $2 the filters as JSON, and
//! $3 and $4 are numbers.

use crate::{Connection, utils};
use anyhow::{Context, Result};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Nullable, Text};
use serde_json::Value;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Architecture,
    Build,
    Firmware,
    Package,
    Service,
    Version,
}

/// Query parameters of a list. As JSON, they are the filters.
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct Params {
    #[serde(skip_serializing)]
    page: Option<i64>,
    #[serde(skip_serializing)]
    size: Option<i64>,
    /// Name of a column, with "-" in front for descending
    #[serde(skip_serializing)]
    sort: Option<String>,
    q: Option<String>,
    version: Option<String>,
    author: Option<String>,
    arch: Option<String>,
    firmware: Option<String>,
    publisher: Option<String>,
    storage: Option<String>,
    active: Option<bool>,
    archived: Option<bool>,
    beta: Option<bool>,
    uploaded: Option<bool>,
}

impl Params {
    /// As parameter $2, with the texts as patterns
    fn filters(&self) -> Result<String> {
        let mut filters = serde_json::to_value(self)?;
        for name in ["q", "version", "author", "arch", "publisher"] {
            if let Value::String(text) = &mut filters[name] {
                *text = utils::fuzzy_search(text);
            }
        }
        Ok(filters.to_string())
    }
}

/// Only packages the user maintains
macro_rules! maintained {
    ($package:literal) => {
        concat!(
            r#"($1 IS NULL OR EXISTS (SELECT 1 FROM package_user_maintainer pm JOIN "user" pu ON pu.id = pm.user_id
                 WHERE pu.username = $1 AND pm.package_id = "#,
            $package,
            "))"
        )
    };
}

/// Condition that holds when a filter is not set
macro_rules! filter {
    ($name:literal, $condition:literal) => {
        concat!("($2::json->>'", $name, "' IS NULL OR ", $condition, ")")
    };
}

const VERSIONS: &str = concat!(
    "SELECT v.id, v.package_id, p.name AS package, v.upstream_version, v.version AS revision,
            COALESCE(v.report_url, '') <> '' AS beta, v.insert_date, COALESCE(b.builds, 0) AS builds,
            COALESCE(b.active, true) AS all_builds_active, COALESCE(b.uploaded, true) AS all_builds_uploaded,
            b.size AS total_size
     FROM version v JOIN package p ON p.id = v.package_id
     LEFT JOIN (SELECT version_id, count(*) AS builds, bool_and(active) AS active,
                       bool_and(storage = 'remote') AS uploaded, sum(size) AS size
                FROM build GROUP BY version_id) b ON b.version_id = v.id
     WHERE ",
    maintained!("v.package_id")
);

const BUILDS: &str = concat!(
    r#"SELECT b.id, b.version_id, v.package_id, p.name AS package, v.upstream_version, v.version AS revision,
            ARRAY(SELECT a.code FROM build_architecture ba JOIN architecture a ON a.id = ba.architecture_id
                  WHERE ba.build_id = b.id ORDER BY a.code) AS architectures,
            f.version || '-' || f.build AS firmware, f.build AS firmware_build, u.username AS publisher,
            b.active, b.signed, b.storage, b.size, b.insert_date
     FROM build b
     JOIN version v ON v.id = b.version_id
     JOIN package p ON p.id = v.package_id
     JOIN firmware f ON f.id = b.firmware_min_id
     LEFT JOIN "user" u ON u.id = b.publisher_user_id
     WHERE "#,
    maintained!("v.package_id")
);

const PACKAGES: &str = concat!(
    r#"SELECT p.id, p.name, p.insert_date,
            (SELECT json_build_object('id', u.id, 'username', u.username) FROM "user" u
             WHERE u.id = p.author_user_id) AS author,
            COALESCE((SELECT json_agg(json_build_object('id', u.id, 'username', u.username) ORDER BY u.username)
                      FROM package_user_maintainer m JOIN "user" u ON u.id = m.user_id
                      WHERE m.package_id = p.id), '[]'::json) AS maintainers,
            COALESCE(dc.download_count, 0) AS download_count,
            COALESCE(dc.recent_download_count, 0) AS recent_download_count,
            (SELECT max(date) FROM download_stat s WHERE s.package_id = p.id) AS last_download_date,
            NOT EXISTS (SELECT 1 FROM build b JOIN version v ON v.id = b.version_id
                        WHERE v.package_id = p.id AND b.active) AS archived
     FROM package p LEFT JOIN package_download_counts dc ON dc.package_id = p.id
     WHERE "#,
    maintained!("p.id")
);

// Downloads are counted for the device ("nas") and for the build it got: builds
// for "noarch" run on every architecture, and those for an old firmware on newer ones.
const ARCHITECTURES: &str = "
    WITH nas AS (
        SELECT architecture_id AS id, sum(count) AS total,
               sum(count) FILTER (WHERE date >= CURRENT_DATE - 90) AS recent,
               sum(count) FILTER (WHERE NOT target_noarch) AS built,
               sum(count) FILTER (WHERE NOT target_noarch AND date >= CURRENT_DATE - 90) AS built_recent
        FROM download_stat GROUP BY architecture_id
    ), noarch AS (
        SELECT sum(count) AS total, sum(count) FILTER (WHERE date >= CURRENT_DATE - 90) AS recent
        FROM download_stat WHERE target_noarch
    )
    SELECT a.id, a.code, COALESCE(nas.total, 0) AS nas_count, COALESCE(nas.recent, 0) AS recent_nas_count,
           COALESCE(nas.built, 0) + COALESCE(noarch.total, 0) AS build_count,
           COALESCE(nas.built_recent, 0) + COALESCE(noarch.recent, 0) AS recent_build_count
    FROM architecture a LEFT JOIN nas ON nas.id = a.id LEFT JOIN noarch ON a.code = 'noarch'";

const FIRMWARES: &str = "
    WITH nas AS (
        SELECT firmware_build AS build, sum(count) AS total,
               sum(count) FILTER (WHERE date >= CURRENT_DATE - 90) AS recent
        FROM download_stat GROUP BY firmware_build
    ), target AS (
        SELECT target_firmware_build AS build, sum(count) AS total,
               sum(count) FILTER (WHERE date >= CURRENT_DATE - 90) AS recent
        FROM download_stat GROUP BY target_firmware_build
    )
    SELECT f.id, f.version, f.build, f.type, COALESCE(nas.total, 0) AS nas_count,
           COALESCE(nas.recent, 0) AS recent_nas_count, COALESCE(target.total, 0) AS build_count,
           COALESCE(target.recent, 0) AS recent_build_count
    FROM firmware f LEFT JOIN nas ON nas.build = f.build LEFT JOIN target ON target.build = f.build";

const SERVICES: &str = "SELECT id, code FROM service";

impl List {
    fn source(self) -> &'static str {
        match self {
            Self::Architecture => ARCHITECTURES,
            Self::Build => BUILDS,
            Self::Firmware => FIRMWARES,
            Self::Package => PACKAGES,
            Self::Service => SERVICES,
            Self::Version => VERSIONS,
        }
    }

    fn filters(self) -> &'static str {
        match self {
            Self::Architecture | Self::Service => filter!("q", "code ILIKE $2::json->>'q'"),
            Self::Firmware => filter!("q", "version || '-' || build ILIKE $2::json->>'q'"),
            Self::Package => concat!(
                filter!("q", "name ILIKE $2::json->>'q'"),
                " AND ",
                filter!("author", "author->>'username' ILIKE $2::json->>'author'"),
                " AND ",
                filter!("archived", "archived = ($2::json->>'archived')::bool")
            ),
            Self::Version => concat!(
                filter!(
                    "q",
                    "package ILIKE $2::json->>'q' OR EXISTS (SELECT 1 FROM displayname d
                     WHERE d.version_id = t.id AND d.displayname ILIKE $2::json->>'q')"
                ),
                " AND ",
                filter!(
                    "version",
                    "upstream_version || '-' || revision ILIKE $2::json->>'version'"
                ),
                " AND ",
                filter!("beta", "beta = ($2::json->>'beta')::bool"),
                " AND ",
                filter!("active", "all_builds_active = ($2::json->>'active')::bool"),
                " AND ",
                filter!("uploaded", "all_builds_uploaded = ($2::json->>'uploaded')::bool")
            ),
            Self::Build => concat!(
                filter!("q", "package ILIKE $2::json->>'q'"),
                " AND ",
                filter!(
                    "version",
                    "upstream_version || '-' || revision ILIKE $2::json->>'version'"
                ),
                " AND ",
                filter!(
                    "arch",
                    "EXISTS (SELECT 1 FROM unnest(architectures) code WHERE code ILIKE $2::json->>'arch')"
                ),
                " AND ",
                filter!("firmware", "starts_with(firmware, $2::json->>'firmware')"),
                " AND ",
                filter!("publisher", "publisher ILIKE $2::json->>'publisher'"),
                " AND ",
                filter!("storage", "storage::text = $2::json->>'storage'"),
                " AND ",
                filter!("active", "active = ($2::json->>'active')::bool")
            ),
        }
    }

    /// Columns to sort by. The first one is the default.
    fn columns(self) -> &'static [&'static str] {
        const COUNTS: [&str; 4] = ["nas_count", "recent_nas_count", "build_count", "recent_build_count"];
        match self {
            Self::Architecture => &["code", COUNTS[0], COUNTS[1], COUNTS[2], COUNTS[3]],
            Self::Firmware => &["type", "build", "version", COUNTS[0], COUNTS[1], COUNTS[2], COUNTS[3]],
            Self::Service => &["code"],
            Self::Package => &[
                "name",
                "author",
                "download_count",
                "recent_download_count",
                "last_download_date",
                "archived",
                "insert_date",
            ],
            Self::Version => &[
                "-insert_date",
                "package",
                "upstream_version",
                "revision",
                "beta",
                "all_builds_active",
                "all_builds_uploaded",
                "total_size",
            ],
            Self::Build => &[
                "-insert_date",
                "package",
                "revision",
                "firmware",
                "publisher",
                "active",
                "signed",
                "storage",
                "size",
            ],
        }
    }

    /// Unknown columns are ignored: only names from `columns` get into the query.
    fn order(self, sort: Option<&str>) -> String {
        let name = |column: &'static str| column.trim_start_matches('-');
        let wanted = sort.and_then(|sort| {
            let found = self.columns().iter().find(|c| name(c) == name_of(sort))?;
            Some((name(found), sort.starts_with('-')))
        });
        let (column, descending) = wanted.unwrap_or_else(|| {
            let default = self.columns()[0];
            (name(default), default.starts_with('-'))
        });
        let expression = match column {
            "author" => "author->>'username'",
            "firmware" => "firmware_build",
            column => column,
        };
        let direction = if descending { "DESC" } else { "ASC" };
        // oldest firmware first within a type, else newest first
        let rest = if self == Self::Firmware { "build, id" } else { "id DESC" };
        format!("{expression} {direction} NULLS LAST, {rest}")
    }

    /// More about a single entry, joined to `t`
    fn details(self) -> Option<&'static str> {
        Some(match self {
            Self::Package => {
                "SELECT t.*, (SELECT COALESCE(json_agg(v ORDER BY v.revision DESC), '[]'::json)
                              FROM ({VERSIONS}) v WHERE v.package_id = t.id) AS versions
                 FROM ({SOURCE}) t WHERE t.id = $3"
            }
            Self::Version => {
                "SELECT t.*, v.report_url, v.distributor, v.distributor_url, v.maintainer, v.maintainer_url, v.license,
                        (SELECT d.displayname FROM displayname d JOIN language l ON l.id = d.language_id
                         WHERE d.version_id = t.id AND l.code = 'enu') AS displayname,
                        ARRAY(SELECT s.code FROM version_service_dependency d JOIN service s ON s.id = d.service_id
                              WHERE d.version_id = t.id ORDER BY s.code) AS services,
                        s.*,
                        (SELECT COALESCE(json_agg(b ORDER BY b.firmware_build DESC, b.id), '[]'::json)
                         FROM ({BUILDS}) b WHERE b.version_id = t.id) AS build_list
                 FROM ({SOURCE}) t JOIN version v ON v.id = t.id
                 CROSS JOIN LATERAL (
                     SELECT COALESCE(sum(count), 0) AS download_count,
                            COALESCE(sum(count) FILTER (WHERE date >= CURRENT_DATE - 90), 0) AS recent_download_count,
                            max(date) AS last_download_date
                     FROM download_stat WHERE build_id IN (SELECT id FROM build WHERE version_id = v.id)) s
                 WHERE t.id = $3"
            }
            Self::Build => {
                "SELECT t.*, f.version || '-' || f.build AS firmware_max, b.path, b.md5, b.checksum, b.changelog,
                        b.install_wizard, b.upgrade_wizard, b.startable, m.dependencies, m.conflicts,
                        (SELECT d.description FROM build_description d JOIN language l ON l.id = d.language_id
                         WHERE d.build_id = t.id AND l.code = 'enu') AS description
                 FROM ({SOURCE}) t JOIN build b ON b.id = t.id
                 LEFT JOIN firmware f ON f.id = b.firmware_max_id
                 LEFT JOIN buildmanifest m ON m.build_id = b.id
                 WHERE t.id = $3"
            }
            _ => return None,
        })
    }
}

fn name_of(sort: &str) -> &str {
    sort.strip_prefix('-').unwrap_or(sort)
}

#[derive(QueryableByName)]
struct Json {
    #[diesel(sql_type = Text)]
    json: String,
}

/// Run a query and return each row as JSON.
fn rows(conn: &mut Connection, sql: &str, user: Option<&str>, filters: &str, a: i64, b: i64) -> Result<Vec<String>> {
    let rows: Vec<Json> = sql_query(format!("SELECT row_to_json(r)::text AS json FROM ({sql}) r"))
        .bind::<Nullable<Text>, _>(user)
        .bind::<Text, _>(filters)
        .bind::<BigInt, _>(a)
        .bind::<BigInt, _>(b)
        .load(conn)?;
    Ok(rows.into_iter().map(|row| row.json).collect())
}

/// One page of a list, as a JSON array
pub fn list(conn: &mut Connection, list: List, params: &Params, user: Option<&str>) -> Result<String> {
    let size = params.size.unwrap_or(20).clamp(1, 100);
    let page = params.page.unwrap_or(1).clamp(1, 1_000_000);
    let sql = format!(
        "SELECT * FROM ({}) t WHERE {} ORDER BY {} LIMIT $3 OFFSET $4",
        list.source(),
        list.filters(),
        list.order(params.sort.as_deref())
    );
    let rows = rows(conn, &sql, user, &params.filters()?, size, (page - 1) * size)?;
    Ok(format!("[{}]", rows.join(",")))
}

/// Everything about an entry, and its neighbours in the list it was opened from
pub fn details(
    conn: &mut Connection,
    list: List,
    id: i32,
    params: &Params,
    user: Option<&str>,
) -> Result<Option<Value>> {
    let Some(sql) = list.details() else { return Ok(None) };
    let sql = sql
        .replace("{SOURCE}", list.source())
        .replace("{VERSIONS}", VERSIONS)
        .replace("{BUILDS}", BUILDS);
    let Some(entry) = rows(conn, &sql, user, "{}", id.into(), 0)?.pop() else {
        return Ok(None);
    };
    let mut entry: Value = serde_json::from_str(&entry)?;
    let sql = format!(
        "SELECT previous, next FROM (
             SELECT id, lag(id) OVER w AS previous, lead(id) OVER w AS next FROM ({}) t WHERE {} WINDOW w AS (ORDER BY {})
         ) n WHERE id = $3",
        list.source(),
        list.filters(),
        list.order(params.sort.as_deref())
    );
    if let Some(neighbours) = rows(conn, &sql, user, &params.filters()?, id.into(), 0)?.pop() {
        let neighbours: Value = serde_json::from_str(&neighbours)?;
        entry["previous"] = neighbours["previous"].clone();
        entry["next"] = neighbours["next"].clone();
    }
    Ok(Some(entry))
}

/// Totals and the newest versions. Only administrators see `unconfirmed_users`.
pub fn dashboard(conn: &mut Connection, user: Option<&str>, admin: bool) -> Result<String> {
    let sql = format!(
        r#"WITH builds AS ({BUILDS}), latest AS (
               SELECT v.*, COALESCE((SELECT sum(s.count) FROM download_stat s JOIN build b ON b.id = s.build_id
                                     WHERE b.version_id = v.id AND s.date >= CURRENT_DATE - 90), 0) AS recent_download_count
               FROM ({VERSIONS} ORDER BY insert_date DESC, id DESC LIMIT 5) v
           )
           SELECT (SELECT count(*) FROM package p WHERE {}) AS packages,
                  (SELECT count(*) FROM builds) AS builds,
                  (SELECT count(*) FROM builds WHERE NOT active) AS inactive_builds,
                  (SELECT COALESCE(sum(count), 0) FROM download_stat s
                   WHERE date >= CURRENT_DATE - 90 AND {}) AS recent_downloads,
                  (SELECT count(*) FROM "user" WHERE confirmed_at IS NULL AND $3 = 1) AS unconfirmed_users,
                  (SELECT COALESCE(json_agg(l ORDER BY l.insert_date DESC, l.id DESC), '[]'::json) FROM latest l) AS versions"#,
        maintained!("p.id"),
        maintained!("s.package_id"),
    );
    let json = rows(conn, &sql, user, "{}", admin.into(), 0)?
        .pop()
        .context("no totals")?;
    if admin {
        return Ok(json);
    }
    let mut totals: Value = serde_json::from_str(&json)?;
    totals["unconfirmed_users"] = Value::Null;
    Ok(totals.to_string())
}

/// The ten most frequent architectures, DSM versions and packages (or versions
/// of one package) among the downloads of the last days
pub fn downloads(conn: &mut Connection, days: i32, package: Option<i32>, user: Option<&str>) -> Result<String> {
    // "latest" tells how many of the downloads were for the newest version
    let sql = format!(
        "WITH stats AS MATERIALIZED (
             SELECT s.package_id, s.build_id, s.architecture_id, s.firmware_build, sum(s.count) AS count
             FROM download_stat s
             WHERE s.date >= CURRENT_DATE - $3::int AND ($4 = 0 OR s.package_id = $4) AND {}
             GROUP BY 1, 2, 3, 4
         ), architectures AS (
             SELECT a.code AS label, sum(s.count) AS count FROM stats s JOIN architecture a ON a.id = s.architecture_id
             GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 10
         ), firmwares AS (
             SELECT f.version AS label, sum(s.count) AS count FROM stats s JOIN firmware f ON f.build = s.firmware_build
             GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 10
         ), versions AS (
             SELECT s.package_id, v.version AS revision,
                    COALESCE(v.upstream_version || '-' || v.version, 'Unknown') AS label, sum(s.count) AS count
             FROM stats s LEFT JOIN build b ON b.id = s.build_id LEFT JOIN version v ON v.id = b.version_id
             GROUP BY 1, 2, 3
         ), packages AS (
             SELECT p.name AS label, p.id, sum(v.count) AS count,
                    COALESCE(sum(v.count) FILTER (WHERE v.revision = (
                        SELECT max(version) FROM version WHERE package_id = p.id)), 0) AS latest,
                    json_agg(json_build_object('label', v.label, 'count', v.count)
                             ORDER BY v.revision DESC NULLS LAST) AS versions
             FROM versions v JOIN package p ON p.id = v.package_id
             GROUP BY p.id, p.name ORDER BY 3 DESC, 1 LIMIT 10
         )
         SELECT (SELECT COALESCE(sum(count), 0) FROM stats) AS total,
                (SELECT COALESCE(json_agg(a), '[]'::json) FROM architectures a) AS architectures,
                (SELECT COALESCE(json_agg(f), '[]'::json) FROM firmwares f) AS firmwares,
                (SELECT COALESCE(json_agg(p), '[]'::json) FROM packages p) AS packages",
        maintained!("s.package_id")
    );
    rows(conn, &sql, user, "{}", days.into(), package.unwrap_or(0).into())?
        .pop()
        .context("no statistics")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_columns_are_sorted_by() {
        assert_eq!(List::Build.order(Some("-size")), "size DESC NULLS LAST, id DESC");
        assert_eq!(
            List::Build.order(Some("insert_date")),
            "insert_date ASC NULLS LAST, id DESC"
        );
        for unknown in ["", "-", "--size", "size; DROP TABLE build", "id"] {
            assert_eq!(
                List::Build.order(Some(unknown)),
                "insert_date DESC NULLS LAST, id DESC",
                "{unknown}"
            );
        }
        assert_eq!(List::Firmware.order(None), "type ASC NULLS LAST, build, id");
    }

    fn query(text: &str) -> Result<Params, actix_web::Error> {
        Ok(actix_web::web::Query::<Params>::from_query(text)?.into_inner())
    }

    #[test]
    fn parameters() {
        let params: Params = query("page=2&size=15&sort=-size&q=a-b&active=false&firmware=7.2").unwrap();
        assert_eq!(
            (params.page, params.size, params.sort.as_deref()),
            (Some(2), Some(15), Some("-size"))
        );
        let filters: Value = serde_json::from_str(&params.filters().unwrap()).unwrap();
        assert_eq!(filters["q"], "%a%b%");
        assert_eq!(filters["active"], false);
        assert_eq!(filters["firmware"], "7.2");
        assert_eq!(filters["beta"], Value::Null);
        assert!(query("active=maybe").is_err());
    }
}
