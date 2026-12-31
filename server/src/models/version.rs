use crate::Connection;
use crate::schema::*;
use crate::{DbId, Dbu32};
use crate::{models::DbPackage, utils};
use chrono::NaiveDateTime;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text, Timestamp};
#[derive(Serialize, Deserialize, Queryable, Associations, Identifiable, Debug, Clone)]
#[diesel(belongs_to(DbPackage, foreign_key = package_id))]
#[diesel(table_name = version)]
pub struct DbVersion {
    pub id: DbId,
    pub package_id: DbId,
    pub ver: Dbu32, // revision
    pub upstream_version: String,
    pub report_url: Option<String>,
    pub distributor: Option<String>,
    pub distributor_url: Option<String>,
    pub maintainer: Option<String>,
    pub maintainer_url: Option<String>,
    pub license: Option<String>,
    pub insert_date: NaiveDateTime,
}

/// Description, changelog and flags belong to builds; the version shows those
/// of its newest build.
#[derive(Serialize, QueryableByName, Debug, Clone)]
pub struct Version {
    #[diesel(sql_type = Integer)]
    pub id: DbId,
    #[diesel(sql_type = Text)]
    pub package: String,
    #[diesel(sql_type = Text)]
    pub displayname: String,
    #[diesel(sql_type = Text)]
    pub description: String,
    #[diesel(sql_type = Text)]
    pub upstream_version: String,
    #[diesel(sql_type = Integer)]
    pub revision: Dbu32,
    #[diesel(sql_type = Nullable<Text>)]
    pub changelog: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub report_url: Option<String>,
    #[diesel(sql_type = Timestamp)]
    pub insert_date: NaiveDateTime,
    #[diesel(sql_type = Nullable<Bool>)]
    pub install_wizard: Option<bool>,
    #[diesel(sql_type = Nullable<Bool>)]
    pub upgrade_wizard: Option<bool>,
    #[diesel(sql_type = Nullable<Bool>)]
    pub startable: Option<bool>,
}

impl DbVersion {
    pub fn find_all(conn: &mut Connection, limit: i64, offset: i64, search_term: String) -> QueryResult<Vec<Version>> {
        sql_query(
            "SELECT v.id, p.name AS package, dn.displayname, COALESCE(d.description, '') AS description,
                    v.upstream_version, v.version AS revision, b.changelog, v.report_url, v.insert_date,
                    b.install_wizard, b.upgrade_wizard, b.startable
             FROM version v
             JOIN package p ON p.id = v.package_id
             JOIN language l ON l.code = 'enu'
             JOIN displayname dn ON dn.version_id = v.id AND dn.language_id = l.id
             LEFT JOIN LATERAL (SELECT * FROM build WHERE version_id = v.id ORDER BY id DESC LIMIT 1) b ON true
             LEFT JOIN build_description d ON d.build_id = b.id AND d.language_id = l.id
             WHERE dn.displayname ILIKE $1
             ORDER BY v.id DESC LIMIT $2 OFFSET $3",
        )
        .bind::<Text, _>(utils::fuzzy_search(&search_term))
        .bind::<BigInt, _>(limit)
        .bind::<BigInt, _>(offset)
        .load(conn)
    }
}
