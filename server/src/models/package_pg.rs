use crate::schema::*;
use crate::{Connection, utils};
use chrono::NaiveDateTime;
use diesel::dsl;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Integer, Nullable, Text, Timestamp};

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
}

const PACKAGES: &str = "
    SELECT p.id, u.username AS author, p.name, dn.displayname, COALESCE(d.description, '') AS description,
           v.upstream_version AS version, v.version AS revision, p.insert_date
    FROM package p
    LEFT JOIN \"user\" u ON u.id = p.author_user_id
    JOIN LATERAL (SELECT * FROM version WHERE package_id = p.id ORDER BY version DESC LIMIT 1) v ON true
    LEFT JOIN language l ON l.code = 'enu'
    LEFT JOIN displayname dn ON dn.version_id = v.id AND dn.language_id = l.id
    LEFT JOIN LATERAL (SELECT bd.description FROM build_description bd JOIN build b ON b.id = bd.build_id
                       WHERE b.version_id = v.id AND bd.language_id = l.id ORDER BY b.id DESC LIMIT 1) d ON true";

impl DbPackage {
    pub fn find_all(conn: &mut Connection, limit: i64, offset: i64, search_term: String) -> QueryResult<Vec<Package>> {
        sql_query(format!(
            "{PACKAGES} WHERE p.name ILIKE $1 ORDER BY p.name LIMIT $2 OFFSET $3"
        ))
        .bind::<Text, _>(utils::fuzzy_search(&search_term))
        .bind::<BigInt, _>(limit)
        .bind::<BigInt, _>(offset)
        .load(conn)
    }

    pub fn find(conn: &mut Connection, package_name: String) -> QueryResult<Option<Package>> {
        sql_query(format!("{PACKAGES} WHERE p.name = $1"))
            .bind::<Text, _>(package_name)
            .get_result(conn)
            .optional()
    }

    pub fn create_package(conn: &mut Connection, author_id: Option<i32>, name: String) -> QueryResult<DbPackage> {
        diesel::insert_into(package::table)
            .values((
                package::author_user_id.eq(author_id),
                package::name.eq(name),
                package::insert_date.eq(dsl::now),
            ))
            .get_result::<DbPackage>(conn)
    }
}
