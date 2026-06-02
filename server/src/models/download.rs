use crate::models::DbArchitecture;
use crate::models::DbBuild;
use crate::schema::*;
use crate::{Connection, DbId};
use chrono::{NaiveDateTime, Utc};
use diesel::prelude::*;

#[derive(Serialize, Deserialize, Queryable, Associations, Identifiable, Debug, Clone)]
#[diesel(belongs_to(DbBuild, foreign_key = build_id))]
#[diesel(belongs_to(DbArchitecture, foreign_key = architecture_id))]
#[diesel(table_name = download)]
pub struct DbDownload {
    pub id: DbId,
    pub build_id: DbId,
    pub architecture_id: DbId,
    pub firmware_build: i32,
    pub ip_address: String,
    pub user_agent: Option<String>,
    pub date: NaiveDateTime,
}

impl DbDownload {
    pub fn create(
        conn: &mut Connection,
        build_id: DbId,
        architecture_id: DbId,
        firmware_build: i32,
        ip_address: &str,
        user_agent: Option<&str>,
    ) -> QueryResult<usize> {
        diesel::insert_into(download::table)
            .values((
                download::build_id.eq(build_id),
                download::architecture_id.eq(architecture_id),
                download::firmware_build.eq(firmware_build),
                download::ip_address.eq(ip_address),
                download::user_agent.eq(user_agent),
                download::date.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)
    }
}
