use crate::DbId;
use crate::schema::*;
use diesel::prelude::*;
#[derive(Serialize, Deserialize, Queryable, Identifiable, Debug, Clone)]
#[diesel(table_name = language)]
pub struct DbLanguage {
    pub id: DbId,
    pub code: String,
    pub name: Option<String>,
}
