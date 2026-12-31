use crate::models::UserName;
use crate::schema::*;
use crate::{Connection, utils};
use chrono::NaiveDateTime;
use diesel::Connection as _;
use diesel::dsl;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, BigInt, Bool, Integer, Nullable, Text, Timestamp};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Queryable, Identifiable, Debug, Clone)]
#[diesel(table_name = package)]
pub struct DbPackage {
    pub id: i32,
    pub author_user_id: Option<i32>,
    pub name: String,
    pub insert_date: Option<NaiveDateTime>,
}

/// A package with its latest version
#[derive(Serialize, QueryableByName, Debug, Clone)]
pub struct Package {
    #[diesel(sql_type = Integer)]
    pub id: i32,
    #[diesel(sql_type = Nullable<Text>)]
    pub author: Option<String>,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub displayname: Option<String>,
    #[diesel(sql_type = Text)]
    pub description: String,
    #[diesel(sql_type = Text)]
    pub version: String,
    #[diesel(sql_type = Integer)]
    pub revision: i32,
    #[diesel(sql_type = Nullable<Timestamp>)]
    pub insert_date: Option<NaiveDateTime>,
    #[diesel(sql_type = BigInt)]
    pub download_count: i64,
    /// In the last 90 days
    #[diesel(sql_type = BigInt)]
    pub recent_download_count: i64,
    #[diesel(sql_type = Bool)]
    pub archived: bool,
}

/// Every package with builds, and its newest version. With an architecture in
/// $1 only builds for it, or for all architectures, count.
const PACKAGES: &str = r#"
    WITH latest AS (
        SELECT DISTINCT ON (v.package_id) v.*
        FROM version v
        WHERE EXISTS (SELECT 1 FROM build b WHERE b.version_id = v.id AND ($1 IS NULL OR EXISTS (
            SELECT 1 FROM build_architecture ba JOIN architecture a ON a.id = ba.architecture_id
            WHERE ba.build_id = b.id AND a.code IN ($1, 'noarch'))))
        ORDER BY v.package_id, v.version DESC
    ), packages AS (
        SELECT p.id, u.username AS author, p.name, dn.displayname, COALESCE(d.description, '') AS description,
               v.upstream_version AS version, v.version AS revision, p.insert_date,
               COALESCE(dc.download_count, 0)::bigint AS download_count,
               COALESCE(dc.recent_download_count, 0)::bigint AS recent_download_count,
               NOT EXISTS (SELECT 1 FROM build b JOIN version av ON av.id = b.version_id
                           WHERE av.package_id = p.id AND b.active) AS archived
        FROM package p
        JOIN latest v ON v.package_id = p.id
        LEFT JOIN "user" u ON u.id = p.author_user_id
        LEFT JOIN language l ON l.code = 'enu'
        LEFT JOIN displayname dn ON dn.version_id = v.id AND dn.language_id = l.id
        LEFT JOIN build_description d ON d.language_id = l.id
              AND d.build_id = (SELECT min(id) FROM build WHERE version_id = v.id)
        LEFT JOIN package_download_counts dc ON dc.package_id = p.id
    ) SELECT * FROM packages"#;

/// Versions with their builds as JSON, newest first. Builds without a file
/// cannot be downloaded.
const DETAILS: &str = "
    SELECT ARRAY(SELECT s.path::text FROM screenshot s WHERE s.package_id = $1 ORDER BY s.id) AS screenshots,
           COALESCE((SELECT json_agg(json_build_object(
               'id', v.id, 'upstream_version', v.upstream_version, 'revision', v.version,
               'beta', COALESCE(v.report_url, '') <> '', 'insert_date', v.insert_date,
               'changelog', (SELECT changelog FROM build WHERE version_id = v.id ORDER BY id DESC LIMIT 1),
               'builds', COALESCE((SELECT json_agg(json_build_object(
                       'id', b.id, 'active', b.active, 'path', b.path,
                       'firmware_min', fmin.version, 'firmware_max', fmax.version,
                       'architectures', ARRAY(SELECT a.code FROM build_architecture ba
                                              JOIN architecture a ON a.id = ba.architecture_id
                                              WHERE ba.build_id = b.id ORDER BY a.code)
                   ) ORDER BY fmin.build DESC, b.id)
                   FROM build b
                   JOIN firmware fmin ON fmin.id = b.firmware_min_id
                   LEFT JOIN firmware fmax ON fmax.id = b.firmware_max_id
                   WHERE b.version_id = v.id AND b.path IS NOT NULL), '[]'::json)
           ) ORDER BY v.version DESC) FROM version v WHERE v.package_id = $1), '[]'::json)::text AS versions";

/// Everything on the page of a package
#[derive(Serialize)]
pub struct PackageDetails {
    #[serde(flatten)]
    pub package: Package,
    pub screenshots: Vec<String>,
    pub versions: serde_json::Value,
}

#[derive(QueryableByName)]
struct DetailsRow {
    #[diesel(sql_type = Array<Text>)]
    screenshots: Vec<String>,
    #[diesel(sql_type = Text)]
    versions: String,
}

impl DbPackage {
    /// Archived packages, which have no active builds, come last.
    pub fn find_all(
        conn: &mut Connection,
        limit: i64,
        offset: i64,
        search_term: String,
        arch: Option<&str>,
    ) -> QueryResult<Vec<Package>> {
        sql_query(format!(
            "{PACKAGES} WHERE name ILIKE $2 OR displayname ILIKE $2 ORDER BY archived, name LIMIT $3 OFFSET $4"
        ))
        .bind::<Nullable<Text>, _>(arch)
        .bind::<Text, _>(utils::fuzzy_search(&search_term))
        .bind::<BigInt, _>(limit)
        .bind::<BigInt, _>(offset)
        .load(conn)
    }

    pub fn find(conn: &mut Connection, package_name: &str) -> anyhow::Result<Option<PackageDetails>> {
        let package: Option<Package> = sql_query(format!("{PACKAGES} WHERE name = $2"))
            .bind::<Nullable<Text>, _>(None::<&str>)
            .bind::<Text, _>(package_name)
            .get_result(conn)
            .optional()?;
        let Some(package) = package else { return Ok(None) };
        let row: DetailsRow = sql_query(DETAILS).bind::<Integer, _>(package.id).get_result(conn)?;
        Ok(Some(PackageDetails {
            package,
            screenshots: row.screenshots,
            versions: serde_json::from_str(&row.versions)?,
        }))
    }

    pub fn create(
        conn: &mut Connection,
        name: &str,
        author_id: Option<i32>,
        maintainers: &[i32],
    ) -> QueryResult<DbPackage> {
        conn.transaction(|conn| {
            let package: DbPackage = diesel::insert_into(package::table)
                .values((
                    package::author_user_id.eq(author_id),
                    package::name.eq(name),
                    package::insert_date.eq(dsl::now),
                ))
                .get_result(conn)?;
            package.set_maintainers(conn, maintainers)?;
            Ok(package)
        })
    }

    pub fn set_people(
        conn: &mut Connection,
        id: i32,
        author_id: Option<i32>,
        maintainers: &[i32],
    ) -> QueryResult<DbPackage> {
        conn.transaction(|conn| {
            let package: DbPackage = diesel::update(package::table.find(id))
                .set(package::author_user_id.eq(author_id))
                .get_result(conn)?;
            package.set_maintainers(conn, maintainers)?;
            Ok(package)
        })
    }

    fn set_maintainers(&self, conn: &mut Connection, users: &[i32]) -> QueryResult<usize> {
        use crate::schema::package_user_maintainer::dsl::{package_id, package_user_maintainer, user_id};
        diesel::delete(package_user_maintainer.filter(package_id.eq(self.id))).execute(conn)?;
        let rows: Vec<_> = users
            .iter()
            .map(|user| (package_id.eq(self.id), user_id.eq(*user)))
            .collect();
        diesel::insert_into(package_user_maintainer)
            .values(rows)
            .on_conflict_do_nothing()
            .execute(conn)
    }
}

/// A package in the admin list
#[derive(Serialize, Debug, Clone)]
pub struct ManagedPackage {
    pub id: i32,
    pub name: String,
    pub insert_date: Option<NaiveDateTime>,
    pub author: Option<UserName>,
    pub maintainers: Vec<UserName>,
    pub download_count: i64,
    pub recent_download_count: i64,
    pub archived: bool,
}

#[derive(QueryableByName)]
struct Activity {
    #[diesel(sql_type = Integer)]
    id: i32,
    #[diesel(sql_type = BigInt)]
    download_count: i64,
    #[diesel(sql_type = BigInt)]
    recent_download_count: i64,
    #[diesel(sql_type = Bool)]
    archived: bool,
}

impl ManagedPackage {
    pub fn find_all(conn: &mut Connection, limit: i64, offset: i64, search_term: String) -> QueryResult<Vec<Self>> {
        let rows: Vec<(DbPackage, Option<UserName>)> = package::table
            .left_join(user::table)
            .filter(package::name.ilike(utils::fuzzy_search(&search_term)))
            .order(package::name)
            .limit(limit)
            .offset(offset)
            .select((package::all_columns, (user::id, user::username).nullable()))
            .load(conn)?;
        let ids: Vec<i32> = rows.iter().map(|(package, _)| package.id).collect();
        let mut maintainers: HashMap<i32, Vec<UserName>> = HashMap::new();
        for (package, user) in package_user_maintainer::table
            .inner_join(user::table)
            .filter(package_user_maintainer::package_id.eq_any(&ids))
            .order(user::username)
            .select((package_user_maintainer::package_id, (user::id, user::username)))
            .load::<(i32, UserName)>(conn)?
        {
            maintainers.entry(package).or_default().push(user);
        }
        let activity: Vec<Activity> = sql_query(
            "SELECT p.id, COALESCE(dc.download_count, 0)::bigint AS download_count,
                    COALESCE(dc.recent_download_count, 0)::bigint AS recent_download_count,
                    NOT EXISTS (SELECT 1 FROM build b JOIN version v ON v.id = b.version_id
                                WHERE v.package_id = p.id AND b.active) AS archived
             FROM package p LEFT JOIN package_download_counts dc ON dc.package_id = p.id
             WHERE p.id = ANY($1)",
        )
        .bind::<Array<Integer>, _>(&ids)
        .load(conn)?;
        let activity: HashMap<i32, Activity> = activity.into_iter().map(|row| (row.id, row)).collect();
        Ok(rows
            .into_iter()
            .map(|(package, author)| Self {
                maintainers: maintainers.remove(&package.id).unwrap_or_default(),
                id: package.id,
                name: package.name,
                insert_date: package.insert_date,
                author,
                download_count: activity.get(&package.id).map_or(0, |a| a.download_count),
                recent_download_count: activity.get(&package.id).map_or(0, |a| a.recent_download_count),
                archived: activity.get(&package.id).is_none_or(|a| a.archived),
            })
            .collect())
    }
}
