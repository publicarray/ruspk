use crate::DbId;
use crate::schema::*;
#[derive(Serialize, Deserialize, Queryable, Identifiable, Debug, Clone)]
#[diesel(table_name = service)]
pub struct DbService {
    pub id: DbId,
    pub code: String,
}
