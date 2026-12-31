pub mod account;
pub mod admin;
pub mod architecture;
pub mod auth;
pub mod build;
pub mod firmware;
pub mod package;
pub mod screenshot;
pub mod service;
pub mod two_factor;
pub mod user;
pub mod version;

use actix_web::error::{Error, ErrorConflict, ErrorInternalServerError, ErrorNotFound};
use actix_web_grants::permissions::{AuthDetails, RolesCheck};
use actix_web_httpauth::extractors::bearer::BearerAuth;

/// Log the cause but do not show it to the client.
pub fn server_error(e: anyhow::Error) -> Error {
    error!("{e:?}");
    ErrorInternalServerError("internal error")
}

/// The username to restrict queries to, or `None` for users who may manage
/// every package.
pub fn maintainer_scope(auth: &AuthDetails, token: &BearerAuth) -> Result<Option<String>, Error> {
    if auth.has_any_role(&["ADMIN", "PACKAGE_ADMIN"]) {
        return Ok(None);
    }
    Ok(Some(crate::claims::decode_jwt(token.token())?.username))
}

/// Like `server_error`, but tell the client when an entry already exists or is missing.
pub fn insert_error(e: diesel::result::Error) -> Error {
    use diesel::result::{DatabaseErrorKind, Error as DbError};
    match e {
        DbError::DatabaseError(DatabaseErrorKind::UniqueViolation, _) => ErrorConflict("Already exists"),
        DbError::NotFound => ErrorNotFound("Not found"),
        e => server_error(e.into()),
    }
}
