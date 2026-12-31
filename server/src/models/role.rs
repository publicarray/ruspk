use crate::schema::*;
use crate::{Connection, DbId};
use diesel::prelude::*;
#[derive(Serialize, Deserialize, Identifiable, Queryable, Debug, Clone)]
#[diesel(table_name = role)]
pub struct DbRole {
    pub id: DbId,
    pub name: String,
    pub description: Option<String>,
}

impl DbRole {
    pub fn find_all(conn: &mut Connection) -> QueryResult<Vec<DbRole>> {
        role::table.order(role::id).load(conn)
    }
}
