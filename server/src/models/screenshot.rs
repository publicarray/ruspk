use crate::Connection;
use crate::DbId;
use crate::STORAGE_PATH;
use crate::{schema::*, utils};
use anyhow::{Result, ensure};
use diesel::prelude::*;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path};

#[derive(Serialize, Deserialize, Queryable, Identifiable, Debug, Clone)]
#[diesel(table_name = screenshot)]
pub struct DbScreenshot {
    pub id: DbId,
    pub package_id: DbId,
    pub path: String,
}

#[derive(Serialize, Deserialize, Queryable, Debug, Clone)]
pub struct Screenshot {
    pub id: DbId,
    pub package: String,
    pub path: String,
}

impl DbScreenshot {
    pub fn find_all(
        conn: &mut Connection,
        limit: i64,
        offset: i64,
        search_term: String,
    ) -> QueryResult<Vec<Screenshot>> {
        screenshot::table
            .order(screenshot::id.desc())
            .filter(package::name.ilike(utils::fuzzy_search(&search_term)))
            .limit(limit)
            .offset(offset)
            .inner_join(package::table)
            .select((screenshot::id, package::name, screenshot::path))
            .load::<Screenshot>(conn)
    }

    pub fn from_package(package_id: DbId, conn: &mut Connection) -> Vec<DbScreenshot> {
        screenshot::table
            .filter(screenshot::package_id.eq(package_id))
            .load::<Self>(conn)
            .expect("Error loading screenshots")
    }

    /// Store an image as the next free `screenshot_N`. `None` if there is no such package.
    pub fn create(conn: &mut Connection, name: &str, extension: &str, image: &[u8]) -> Result<Option<Self>> {
        let Some(package_id) = package::table
            .filter(package::name.eq(name))
            .select(package::id)
            .first::<DbId>(conn)
            .optional()?
        else {
            return Ok(None);
        };
        // the name becomes a directory
        ensure!(crate::spk::is_valid_package_name(name), "invalid package name {name}");
        std::fs::create_dir_all(Path::new(&*STORAGE_PATH).join(name))?;
        for n in 1.. {
            let path = format!("{name}/screenshot_{n}.{extension}");
            // files may be missing locally when a CDN has them
            let taken = diesel::select(diesel::dsl::exists(
                screenshot::table.filter(screenshot::path.eq(&path)),
            ))
            .get_result::<bool>(conn)?;
            if taken {
                continue;
            }
            let file = Path::new(&*STORAGE_PATH).join(&path);
            let mut output = match File::create_new(&file) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                other => other?,
            };
            let stored = output.write_all(image).map_err(anyhow::Error::from).and_then(|()| {
                Ok(diesel::insert_into(screenshot::table)
                    .values((screenshot::package_id.eq(package_id), screenshot::path.eq(&path)))
                    .get_result::<Self>(conn)?)
            });
            if stored.is_err() {
                let _ = std::fs::remove_file(&file);
            }
            return stored.map(Some);
        }
        unreachable!()
    }

    pub fn delete(conn: &mut Connection, id: DbId) -> QueryResult<usize> {
        let paths: Vec<String> = diesel::delete(screenshot::table.filter(screenshot::id.eq(id)))
            .returning(screenshot::path)
            .get_results(conn)?;
        for path in &paths {
            // paths come from the database: never let an odd one escape the directory
            if Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) {
                let _ = std::fs::remove_file(Path::new(&*STORAGE_PATH).join(path));
            }
        }
        Ok(paths.len())
    }
}
