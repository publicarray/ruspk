//! Lists, details, dashboard and download charts of the admin pages

use crate::admin::{self, List, Params};
use crate::api::{maintainer_scope, server_error};
use crate::{AppData, DbConn};
use actix_web::error::{ErrorForbidden, ErrorNotFound};
use actix_web::{Error, HttpResponse, get, web};
use actix_web_grants::permissions::{AuthDetails, RolesCheck};
use actix_web_grants::proc_macro::has_any_role;
use actix_web_httpauth::extractors::bearer::BearerAuth;
use anyhow::Result;

async fn query<T: Send + 'static>(
    data: web::Data<AppData>,
    f: impl FnOnce(&mut DbConn) -> Result<T> + Send + 'static,
) -> Result<T, Error> {
    web::block(move || f(&mut data.pool.get()?))
        .await?
        .map_err(server_error)
}

fn json(body: String) -> HttpResponse {
    HttpResponse::Ok().content_type("application/json").body(body)
}

#[get("/admin/dashboard")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN", "DEVELOPER")]
pub async fn dashboard(auth: AuthDetails, token: BearerAuth, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let user = maintainer_scope(&auth, &token)?;
    let is_admin = auth.has_any_role(&["ADMIN"]);
    query(data, move |conn| admin::dashboard(conn, user.as_deref(), is_admin))
        .await
        .map(json)
}

#[derive(Deserialize)]
pub struct Period {
    days: i32,
    package: Option<i32>,
}

#[get("/admin/downloads")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN", "DEVELOPER")]
pub async fn downloads(
    period: web::Query<Period>,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let user = maintainer_scope(&auth, &token)?;
    let days = period.days.clamp(1, 366);
    query(data, move |conn| {
        admin::downloads(conn, days, period.package, user.as_deref())
    })
    .await
    .map(json)
}

/// Developers see versions and builds of the packages they maintain, as in spkrepo.
fn check_access(list: List, auth: &AuthDetails) -> Result<(), Error> {
    let allowed = match list {
        List::Version | List::Build => auth.has_any_role(&["ADMIN", "PACKAGE_ADMIN", "DEVELOPER"]),
        _ => auth.has_any_role(&["ADMIN", "PACKAGE_ADMIN"]),
    };
    allowed.then_some(()).ok_or_else(|| ErrorForbidden("not allowed"))
}

#[get("/admin/{list}")]
pub async fn get_all(
    list: web::Path<List>,
    params: web::Query<Params>,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    check_access(*list, &auth)?;
    let user = maintainer_scope(&auth, &token)?;
    query(data, move |conn| admin::list(conn, *list, &params, user.as_deref()))
        .await
        .map(json)
}

/// The parameters are those of the list the entry was opened from.
#[get("/admin/{list}/{id}")]
pub async fn get(
    path: web::Path<(List, i32)>,
    params: web::Query<Params>,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let (list, id) = path.into_inner();
    check_access(list, &auth)?;
    let user = maintainer_scope(&auth, &token)?;
    let entry = query(data, move |conn| {
        admin::details(conn, list, id, &params, user.as_deref())
    })
    .await?
    .ok_or_else(|| ErrorNotFound("not found"))?;
    Ok(HttpResponse::Ok().json(entry))
}
