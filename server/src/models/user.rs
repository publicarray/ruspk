use crate::models::DbRole;
use crate::schema::*;
use crate::two_factor::{self, State};
use crate::{Connection, DbId, password, utils};
use chrono::{NaiveDateTime, Utc};
use diesel::Connection as _;
use diesel::prelude::*;
use rand::Rng;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// A user with the secrets that must not leave the server.
#[derive(Queryable, Selectable, Clone)]
#[diesel(table_name = user)]
pub struct Account {
    pub id: DbId,
    pub username: String,
    pub email: String,
    pub password: String,
    pub api_key: Option<String>,
    pub active: bool,
    pub confirmed_at: Option<NaiveDateTime>,
    /// Changes with the password, which ends all sessions, also those in spkrepo
    pub fs_uniquifier: String,
    /// `two_factor::State`, if it is on
    #[diesel(column_name = ruspk_two_factor)]
    pub two_factor: Option<String>,
}

/// A user in the admin list
#[derive(Serialize, Debug, Clone)]
pub struct User {
    pub id: DbId,
    pub username: String,
    pub email: String,
    pub active: bool,
    pub confirmed_at: Option<NaiveDateTime>,
    pub two_factor: bool,
    pub roles: Vec<String>,
}

#[derive(Serialize, Queryable, Debug, Clone)]
pub struct UserName {
    pub id: DbId,
    pub username: String,
}

/// The profile of the current user
#[derive(Serialize, Debug, Clone)]
pub struct Profile {
    pub id: DbId,
    pub username: String,
    pub email: String,
    pub active: bool,
    pub api_key: Option<String>,
    pub confirmed_at: Option<NaiveDateTime>,
    pub two_factor: TwoFactor,
    pub roles: Vec<DbRole>,
}

#[derive(Serialize, Debug, Clone)]
pub struct TwoFactor {
    pub enabled: bool,
    pub required: bool,
    /// The server has the settings for it
    pub available: bool,
    pub recovery_codes: usize,
}

/// Why a change was not made
#[derive(Debug)]
pub enum ChangeError {
    Refused(String),
    Db(diesel::result::Error),
}

impl From<diesel::result::Error> for ChangeError {
    fn from(e: diesel::result::Error) -> Self {
        Self::Db(e)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hex(&hash.finalize()[..16])
}

fn random_hex<const N: usize>() -> String {
    let mut bytes = [0u8; N];
    rand::rngs::OsRng.fill(&mut bytes[..]);
    hex(&bytes)
}

impl Account {
    pub fn by_id(conn: &mut Connection, id: DbId) -> QueryResult<Option<Self>> {
        user::table.find(id).select(Self::as_select()).first(conn).optional()
    }

    pub fn by_username(conn: &mut Connection, username: &str) -> QueryResult<Option<Self>> {
        user::table
            .filter(user::username.eq(username))
            .select(Self::as_select())
            .first(conn)
            .optional()
    }

    /// Ignores case, but prefers an exact match.
    pub fn by_email(conn: &mut Connection, email: &str) -> QueryResult<Option<Self>> {
        user::table
            .filter(lower(user::email).eq(email.to_lowercase()))
            .order((user::email.eq(email).desc(), user::id))
            .select(Self::as_select())
            .first(conn)
            .optional()
    }

    /// The active user with this password
    pub fn login(
        conn: &mut Connection,
        username: Option<&str>,
        email: Option<&str>,
        password: &str,
    ) -> QueryResult<Option<Self>> {
        let account = match (email, username) {
            (Some(email), _) => Self::by_email(conn, email)?,
            (None, Some(username)) => Self::by_username(conn, username)?,
            (None, None) => None,
        };
        let Some(account) = account else {
            password::verify_unknown_user(password);
            return Ok(None);
        };
        Ok((password::verify(password, &account.password) && account.active).then_some(account))
    }

    /// Create an account as spkrepo does: inactive until an administrator
    /// activates it. Returns `None` if the username or address is taken.
    pub fn register(conn: &mut Connection, username: &str, email: &str, hash: &str) -> QueryResult<Option<Self>> {
        if Self::by_email(conn, email)?.is_some() {
            return Ok(None);
        }
        diesel::insert_into(user::table)
            .values((
                user::username.eq(username),
                user::email.eq(email),
                user::password.eq(hash),
                user::active.eq(false),
                user::fs_uniquifier.eq(random_hex::<16>()),
            ))
            .on_conflict_do_nothing()
            .returning(Self::as_returning())
            .get_result(conn)
            .optional()
    }

    /// Create an active, confirmed account with roles.
    pub fn create(conn: &mut Connection, username: &str, email: &str, hash: &str, roles: &[&str]) -> QueryResult<Self> {
        conn.transaction(|conn| {
            let account = diesel::insert_into(user::table)
                .values((
                    user::username.eq(username),
                    user::email.eq(email),
                    user::password.eq(hash),
                    user::active.eq(true),
                    user::confirmed_at.eq(Utc::now().naive_utc()),
                    user::fs_uniquifier.eq(random_hex::<16>()),
                ))
                .returning(Self::as_returning())
                .get_result(conn)?;
            for name in roles {
                // fails if the role is missing
                let role: DbId = role::table.filter(role::name.eq(name)).select(role::id).first(conn)?;
                diesel::insert_into(user_role::table)
                    .values((user_role::user_id.eq(account.id), user_role::role_id.eq(role)))
                    .execute(conn)?;
            }
            Ok(account)
        })
    }

    /// Set the password and end all sessions. Does nothing and returns `None`
    /// if the password has been changed since `self` was loaded. `revoke_api_key`
    /// is for resets: somebody else may have had access to the account.
    pub fn set_password(&self, conn: &mut Connection, hash: &str, revoke_api_key: bool) -> QueryResult<Option<Self>> {
        diesel::update(
            user::table
                .find(self.id)
                .filter(user::fs_uniquifier.eq(&self.fs_uniquifier))
                .filter(user::password.eq(&self.password)),
        )
        .set((
            user::password.eq(hash),
            user::fs_uniquifier.eq(random_hex::<16>()),
            revoke_api_key.then(|| user::api_key.eq(None::<String>)),
        ))
        .returning(Self::as_returning())
        .get_result(conn)
        .optional()
    }

    pub fn confirm(&self, conn: &mut Connection) -> QueryResult<usize> {
        diesel::update(user::table.find(self.id).filter(user::confirmed_at.is_null()))
            .set(user::confirmed_at.eq(Utc::now().naive_utc()))
            .execute(conn)
    }

    pub fn roles(&self, conn: &mut Connection) -> QueryResult<Vec<DbRole>> {
        role::table
            .inner_join(user_role::table)
            .filter(user_role::user_id.eq(self.id))
            .order(role::id)
            .select((role::id, role::name, role::description))
            .load(conn)
    }

    /// Identifies the sessions of the current password
    pub fn session(&self) -> String {
        digest(&["session", &self.fs_uniquifier])
    }

    /// Makes a reset link work only until the password changes
    pub fn reset_check(&self) -> String {
        digest(&["reset", &self.fs_uniquifier, &self.password, &self.email])
    }

    /// Makes a confirmation link work only for the address it was sent to
    pub fn confirm_check(&self) -> String {
        digest(&["confirm", &self.fs_uniquifier, &self.email])
    }

    pub fn enable_two_factor(&self, conn: &mut Connection, state: &State) -> QueryResult<Option<Self>> {
        diesel::update(
            user::table
                .find(self.id)
                .filter(user::fs_uniquifier.eq(&self.fs_uniquifier))
                .filter(user::ruspk_two_factor.is_null()),
        )
        .set((
            user::ruspk_two_factor.eq(state.to_text()),
            user::fs_uniquifier.eq(random_hex::<16>()),
        ))
        .returning(Self::as_returning())
        .get_result(conn)
        .optional()
    }

    pub fn disable_two_factor(conn: &mut Connection, ids: &[DbId]) -> QueryResult<usize> {
        diesel::update(user::table.filter(user::id.eq_any(ids).and(user::ruspk_two_factor.is_not_null())))
            .set(user::ruspk_two_factor.eq(None::<String>))
            .execute(conn)
    }

    /// Replace the state, unless it has changed since `self` was loaded
    fn set_two_factor(&self, conn: &mut Connection, state: &State) -> QueryResult<bool> {
        let rows = diesel::update(
            user::table
                .find(self.id)
                .filter(user::ruspk_two_factor.eq(&self.two_factor)),
        )
        .set(user::ruspk_two_factor.eq(state.to_text()))
        .execute(conn)?;
        Ok(rows == 1)
    }

    /// Whether a two-factor or recovery code is valid. It cannot be used again,
    /// also not by a request at the same time.
    pub fn use_code(&self, conn: &mut Connection, code: &str) -> QueryResult<bool> {
        let state = self.two_factor.as_deref().and_then(State::parse);
        match state.and_then(|state| state.use_code(self.id, code, Utc::now().timestamp())) {
            Some(state) => self.set_two_factor(conn, &state),
            None => Ok(false),
        }
    }

    /// New recovery codes instead of the old ones
    pub fn renew_recovery(&self, conn: &mut Connection) -> QueryResult<Option<Vec<String>>> {
        // `use_code` has just changed it
        let Some(account) = Self::by_id(conn, self.id)? else {
            return Ok(None);
        };
        let Some(mut state) = account.two_factor.as_deref().and_then(State::parse) else {
            return Ok(None);
        };
        let codes = state.renew_recovery(self.id);
        Ok(account.set_two_factor(conn, &state)?.then_some(codes))
    }

    pub fn into_profile(self, roles: Vec<DbRole>) -> Profile {
        Profile {
            two_factor: TwoFactor {
                enabled: self.two_factor.is_some(),
                required: two_factor::is_required(roles.iter().map(|role| role.name.as_str())),
                available: two_factor::is_available(),
                recovery_codes: self
                    .two_factor
                    .as_deref()
                    .and_then(State::parse)
                    .map_or(0, |state| state.recovery_left()),
            },
            id: self.id,
            username: self.username,
            email: self.email,
            active: self.active,
            api_key: self.api_key,
            confirmed_at: self.confirmed_at,
            roles,
        }
    }
}

diesel::define_sql_function! { fn lower(value: diesel::sql_types::Text) -> diesel::sql_types::Text; }

/// There has to be somebody left who can undo a change.
fn check_admin_left(conn: &mut Connection) -> Result<(), ChangeError> {
    let admins: i64 = user_role::table
        .inner_join(user::table)
        .inner_join(role::table)
        .filter(role::name.eq("admin").and(user::active.eq(true)))
        .count()
        .get_result(conn)?;
    if admins == 0 {
        return Err(ChangeError::Refused(
            "At least one active administrator is needed".into(),
        ));
    }
    Ok(())
}

/// New accounts show that they own the address before they can be activated.
/// Accounts that already are active are left alone.
fn check_confirmed(conn: &mut Connection, ids: &[DbId]) -> Result<(), ChangeError> {
    let unconfirmed: Vec<String> = user::table
        .filter(user::id.eq_any(ids))
        .filter(user::active.eq(false).and(user::confirmed_at.is_null()))
        .order(user::username)
        .select(user::username)
        .load(conn)?;
    if !unconfirmed.is_empty() {
        return Err(ChangeError::Refused(format!(
            "E-mail address not confirmed yet: {}",
            unconfirmed.join(", ")
        )));
    }
    Ok(())
}

impl User {
    pub fn find_all(conn: &mut Connection, limit: i64, offset: i64, search_term: String) -> QueryResult<Vec<User>> {
        type Row = (DbId, String, String, bool, Option<NaiveDateTime>, bool);
        let search = utils::fuzzy_search(&search_term);
        let rows: Vec<Row> = user::table
            .filter(user::username.ilike(&search).or(user::email.ilike(&search)))
            .order((user::active.desc(), user::username))
            .limit(limit)
            .offset(offset)
            .select((
                user::id,
                user::username,
                user::email,
                user::active,
                user::confirmed_at,
                user::ruspk_two_factor.is_not_null(),
            ))
            .load(conn)?;
        let ids: Vec<DbId> = rows.iter().map(|row| row.0).collect();
        let mut roles: HashMap<DbId, Vec<String>> = HashMap::new();
        for (id, name) in user_role::table
            .inner_join(role::table)
            .filter(user_role::user_id.eq_any(ids))
            .order(role::id)
            .select((user_role::user_id, role::name))
            .load::<(DbId, String)>(conn)?
        {
            roles.entry(id).or_default().push(name);
        }
        Ok(rows
            .into_iter()
            .map(|(id, username, email, active, confirmed_at, two_factor)| User {
                id,
                username,
                email,
                active,
                confirmed_at,
                two_factor,
                roles: roles.remove(&id).unwrap_or_default(),
            })
            .collect())
    }

    pub fn names(conn: &mut Connection) -> QueryResult<Vec<UserName>> {
        user::table
            .order(user::username)
            .select((user::id, user::username))
            .load(conn)
    }

    pub fn update(
        conn: &mut Connection,
        id: DbId,
        username: &str,
        roles: &[String],
        active: bool,
    ) -> Result<(), ChangeError> {
        conn.transaction(|conn| {
            if active {
                check_confirmed(conn, &[id])?;
            }
            let role_ids: Vec<DbId> = role::table
                .filter(role::name.eq_any(roles))
                .select(role::id)
                .load(conn)?;
            if role_ids.len() != roles.len() {
                return Err(ChangeError::Refused("Unknown role".into()));
            }
            let rows = diesel::update(user::table.find(id))
                .set((user::username.eq(username), user::active.eq(active)))
                .execute(conn)?;
            if rows == 0 {
                return Err(diesel::result::Error::NotFound.into());
            }
            diesel::delete(user_role::table.filter(user_role::user_id.eq(id))).execute(conn)?;
            let new: Vec<_> = role_ids
                .into_iter()
                .map(|role| (user_role::user_id.eq(id), user_role::role_id.eq(role)))
                .collect();
            diesel::insert_into(user_role::table).values(new).execute(conn)?;
            check_admin_left(conn)
        })
    }

    pub fn set_active(conn: &mut Connection, ids: &[DbId], active: bool) -> Result<usize, ChangeError> {
        conn.transaction(|conn| {
            if active {
                check_confirmed(conn, ids)?;
            }
            let rows = diesel::update(user::table.filter(user::id.eq_any(ids)))
                .set(user::active.eq(active))
                .execute(conn)?;
            check_admin_left(conn)?;
            Ok(rows)
        })
    }

    pub fn delete(conn: &mut Connection, id: DbId) -> Result<usize, ChangeError> {
        conn.transaction(|conn| {
            diesel::delete(user_role::table.filter(user_role::user_id.eq(id))).execute(conn)?;
            diesel::delete(package_user_maintainer::table.filter(package_user_maintainer::user_id.eq(id)))
                .execute(conn)?;
            diesel::update(build::table.filter(build::publisher_user_id.eq(id)))
                .set(build::publisher_user_id.eq(None::<DbId>))
                .execute(conn)?;
            let rows = diesel::delete(user::table.filter(user::id.eq(id))).execute(conn)?;
            check_admin_left(conn)?;
            Ok(rows)
        })
    }

    /// Returns the new key, or `None` if there is no such active user.
    pub fn generate_api_key(conn: &mut Connection, username: &str) -> QueryResult<Option<String>> {
        // 32 random bytes as hex, like spkrepo
        let key = random_hex::<32>();
        let rows = diesel::update(user::table.filter(user::username.eq(username).and(user::active.eq(true))))
            .set(user::api_key.eq(&key))
            .execute(conn)?;
        Ok((rows == 1).then_some(key))
    }
}
