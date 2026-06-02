use crate::{schema::*, utils, Connection, DbId};
use diesel::prelude::*;

#[derive(Serialize, Deserialize, Queryable, Identifiable, Debug, Clone)]
#[diesel(table_name = firmware)]
pub struct DbFirmware {
    pub id: DbId,
    pub version: String,
    pub build: i32,
    pub firmware_type: String,
}

impl DbFirmware {
    pub fn find_all(
        conn: &mut Connection,
        limit: i64,
        offset: i64,
        search_term: String,
    ) -> QueryResult<Vec<DbFirmware>> {
        firmware::table
            .order(firmware::build.desc())
            .filter(firmware::version.ilike(utils::fuzzy_search(&search_term)))
            .limit(limit)
            .offset(offset)
            .load::<DbFirmware>(conn)
    }

    pub fn create(conn: &mut Connection, version: String, build: i32) -> QueryResult<DbFirmware> {
        let firmware = diesel::insert_into(firmware::table)
            .values(&(firmware::version.eq(version), firmware::build.eq(build)))
            .get_result::<DbFirmware>(conn)?;
        Ok(firmware)
    }

    pub fn delete(conn: &mut Connection, id: DbId) -> QueryResult<usize> {
        let result = diesel::delete(firmware::table.filter(firmware::id.eq(id))).execute(conn)?;
        Ok(result)
    }

    /// Returns the major DSM version (e.g. 6, 7) for the closest firmware <= build.
    pub fn major_from_build(conn: &mut Connection, build: i32) -> Option<i8> {
        let fw = firmware::table
            .filter(firmware::build.le(build))
            .order(firmware::build.desc())
            .first::<DbFirmware>(conn)
            .ok()?;
        let major = fw.version.split('.').next()?.parse::<i8>().ok()?;
        Some(major)
    }
}
