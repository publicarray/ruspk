//! `ruspk migrate`: create the database or bring it to spkrepo's schema.
//!
//! `migrations/postgres` mirrors spkrepo's Alembic migrations. Every step checks
//! and updates spkrepo's own `alembic_version`, so all of them can run each time,
//! and `ruspk migrate`, the Diesel CLI and `flask db upgrade` are interchangeable.
//! Only the last one is our own: a column for two-factor login, which spkrepo ignores.

use crate::Connection;
use anyhow::{Result, anyhow, bail};
use diesel::migration::{Migration, MigrationSource};
use diesel::pg::Pg;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Text};
use diesel::{Connection as _, sql_query};
use diesel_migrations::{EmbeddedMigrations, embed_migrations};

const MIGRATIONS: EmbeddedMigrations = embed_migrations!("../migrations/postgres");

/// The spkrepo revision this version of ruspk is written for.
const REVISION: &str = "122f1470036c";

#[derive(QueryableByName)]
struct Exists {
    #[diesel(sql_type = Bool)]
    exists: bool,
}

#[derive(QueryableByName)]
struct Revision {
    #[diesel(sql_type = Text)]
    version_num: String,
}

fn revision(conn: &mut Connection) -> Result<Option<String>> {
    let table: Exists = sql_query("SELECT to_regclass('alembic_version') IS NOT NULL AS exists").get_result(conn)?;
    if !table.exists {
        return Ok(None);
    }
    let row: Option<Revision> = sql_query("SELECT version_num FROM alembic_version")
        .get_result(conn)
        .optional()?;
    Ok(row.map(|r| r.version_num))
}

/// The one column that spkrepo does not have
fn has_two_factor(conn: &mut Connection) -> Result<bool> {
    let column: Exists = sql_query(
        "SELECT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('\"user\"')
                        AND attname = 'ruspk_two_factor' AND NOT attisdropped) AS exists",
    )
    .get_result(conn)?;
    Ok(column.exists)
}

/// Run all migrations in one transaction: either all of them apply or none.
pub fn run(conn: &mut Connection) -> Result<()> {
    conn.transaction(|conn| {
        sql_query("SELECT pg_advisory_xact_lock(hashtext('ruspk migrate'))").execute(conn)?;
        let before = revision(conn)?;
        let had_two_factor = has_two_factor(conn)?;
        let mut migrations = MigrationSource::<Pg>::migrations(&MIGRATIONS).map_err(|e| anyhow!(e))?;
        migrations.sort_by_key(|m| m.name().to_string());
        for migration in &migrations {
            migration
                .run(conn)
                .map_err(|e| anyhow!("migration {} failed, nothing was changed: {e}", migration.name()))?;
        }
        match (before, revision(conn)?) {
            (Some(b), Some(a)) if a == REVISION && a == b && had_two_factor => {
                info!("The database is up to date ({a})")
            }
            (Some(b), Some(a)) if a == REVISION && a == b => info!("Added the column for two-factor login ({a})"),
            (b, Some(a)) if a == REVISION => {
                info!(
                    "Migrated the database from {} to {a}",
                    b.as_deref().unwrap_or("nothing")
                )
            }
            (_, a) => bail!(
                "the database is at revision {}, which this version of ruspk does not know",
                a.as_deref().unwrap_or("(none)")
            ),
        }
        Ok(())
    })
}

/// Warn at startup when the database does not have the expected schema.
pub fn check(conn: &mut Connection) {
    match revision(conn) {
        Ok(Some(r)) if r == REVISION => match has_two_factor(conn) {
            Ok(true) => {}
            Ok(false) => {
                error!("The database has no column for two-factor login, nobody can log in. Run: ruspk migrate")
            }
            Err(e) => error!("Could not check the database: {e:#}"),
        },
        Ok(r) => error!(
            "The database is at revision {}, but this version of ruspk needs {REVISION}. Make a backup, then run: ruspk migrate",
            r.as_deref().unwrap_or("(none)")
        ),
        Err(e) => error!("Could not check the database revision: {e:#}"),
    }
}
