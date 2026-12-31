use crate::Connection;
use crate::DbId;
use crate::Dbu32;
use crate::models::DbArchitecture;
use crate::models::DbVersion;
use crate::schema::*;
use crate::{models::BuildArchitecture, utils};
use chrono::NaiveDateTime;
use diesel::QueryDsl;
use diesel::prelude::*;

#[derive(Serialize, Deserialize, Queryable, Associations, Identifiable, Debug, Clone)]
#[diesel(belongs_to(DbVersion, foreign_key = version_id))]
#[diesel(table_name = build)]
pub struct DbBuild {
    pub id: DbId,
    pub version_id: DbId,
    pub publisher_user_id: Option<DbId>,
    pub checksum: Option<String>,
    pub size: Option<i32>,
    pub path: Option<String>,
    pub md5: Option<String>,
    pub insert_date: NaiveDateTime,
    pub active: bool,
    pub firmware_min_id: DbId,
    pub firmware_max_id: Option<DbId>,
    pub changelog: Option<String>,
    pub signed: bool,
    pub install_wizard: Option<bool>,
    pub upgrade_wizard: Option<bool>,
    pub startable: Option<bool>,
}

#[derive(Serialize, Deserialize, Identifiable, Queryable, Debug, Clone)]
#[diesel(table_name = build)]
pub struct BuildTmp {
    pub id: DbId,
    pub package: String,
    pub upstream_version: String,
    pub revision: Dbu32,
    pub firmware_version: String,
    pub firmware_build: i32,
    pub publisher: Option<String>,
    pub insert_date: NaiveDateTime,
    pub active: bool,
    pub signed: bool,
    pub path: Option<String>,
}

#[derive(Serialize, Deserialize, Identifiable, Queryable, Debug, Clone)]
#[diesel(table_name = build)]
pub struct Build {
    pub id: DbId,
    pub package: String,
    pub upstream_version: String,
    pub revision: Dbu32,
    pub architectures: Vec<String>,
    pub firmware: String,
    pub publisher: Option<String>,
    pub insert_date: NaiveDateTime,
    pub active: bool,
    pub signed: bool,
    pub path: Option<String>,
}

impl DbBuild {
    /// Add Architectures as an array to build
    fn b_create_build(b: BuildTmp, architectures: Vec<String>) -> Build {
        Build {
            id: b.id,
            package: b.package,
            upstream_version: b.upstream_version,
            revision: b.revision,
            architectures,
            firmware: format!("{}-{}", b.firmware_version, b.firmware_build),
            publisher: b.publisher,
            insert_date: b.insert_date,
            active: b.active,
            signed: b.signed,
            path: b.path,
        }
    }

    pub fn find_all(conn: &mut Connection, limit: i64, offset: i64, search_term: String) -> QueryResult<Vec<Build>> {
        // https://github.com/ChristophWurst/diesel_many_to_many/
        // https://www.reddit.com/r/rust/comments/frkta2/manytomany_relationships_in_diesel_does_anybody/
        // https://stackoverflow.com/questions/52279553/what-is-the-standard-pattern-to-relate-three-tables-many-to-many-relation-with
        // https://docs.diesel.rs/1.4.x/diesel/query_dsl/trait.BelongingToDsl.html
        // https://docs.diesel.rs/1.4.x/diesel/associations/trait.GroupedBy.html
        // https://docs.diesel.rs/1.4.x/diesel/associations/index.html
        let builds_tmp = build::table
            .order(build::id.desc())
            .filter(package::name.ilike(utils::fuzzy_search(&search_term)))
            .limit(limit)
            .offset(offset)
            .inner_join(version::table.inner_join(package::table))
            .inner_join(firmware::table.on(firmware::id.eq(build::firmware_min_id)))
            .left_join(user::table)
            .select((
                build::id,
                package::name,
                version::upstream_version,
                version::ver,
                firmware::version,
                firmware::build,
                user::username.nullable(),
                build::insert_date,
                build::active,
                build::signed,
                build::path,
            ))
            .load::<BuildTmp>(conn)?;

        let builds_architectures = BuildArchitecture::belonging_to(&builds_tmp)
            .inner_join(architecture::table)
            .load::<(BuildArchitecture, DbArchitecture)>(conn)?
            .grouped_by(&builds_tmp);

        // Reduce the database result to match Build struct
        let builds = builds_tmp
            .into_iter()
            .zip(builds_architectures)
            .map(|(b, ba_a)| {
                // move data from BuildTmp to Build struct
                DbBuild::b_create_build(
                    b,
                    ba_a.into_iter()
                        // drop BuildArchitecture and only get Architecture.code
                        .map(|(_, a)| a.code)
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        Ok(builds)
    }
}
