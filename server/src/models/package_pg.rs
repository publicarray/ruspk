use crate::models::UserName;
use crate::schema::*;
use crate::{Connection, utils};
use chrono::NaiveDateTime;
use diesel::Connection as _;
use diesel::dsl;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Integer, Nullable, Text, Timestamp};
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
            .filter(package_user_maintainer::package_id.eq_any(ids))
            .order(user::username)
            .select((package_user_maintainer::package_id, (user::id, user::username)))
            .load::<(i32, UserName)>(conn)?
        {
            maintainers.entry(package).or_default().push(user);
        }
        Ok(rows
            .into_iter()
            .map(|(package, author)| Self {
                maintainers: maintainers.remove(&package.id).unwrap_or_default(),
                id: package.id,
                name: package.name,
                insert_date: package.insert_date,
                author,
            })
            .collect())
    }
}
