use crate::api::{maintainer_scope, server_error};
use crate::builds::{self, Action, Delete};
use crate::models::DbBuild;
use crate::{AppData, DbId, utils};
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, post, put, web};
use actix_web_grants::permissions::AuthDetails;
use actix_web_grants::proc_macro::has_any_role;
use actix_web_httpauth::extractors::bearer::BearerAuth;

#[get("/api/build")]
// pub async fn get_builds(req: HttpRequest, json_data: web::Json<utils::Paginate>, data: web::Data<AppData>) -> Result<HttpResponse, Error>{
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    // let (q_limit, q_offset) = utils::paginate_qs(req.query_string());
    // let limit = json_data.size.unwrap_or(q_limit);
    // let offset = json_data.page.unwrap_or(q_offset);

    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbBuild::find_all(&mut conn, limit, offset, q))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;

    Ok(HttpResponse::Ok().json(response))
}

#[derive(Deserialize)]
pub struct Selection {
    #[serde(default)]
    ids: Vec<DbId>,
    #[serde(default)]
    version_ids: Vec<DbId>,
}

async fn run(
    action: Action,
    selection: Selection,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<Vec<builds::Outcome>, Error> {
    let username = maintainer_scope(&auth, &token)?;
    let shared = data.clone();
    let targets = web::block(move || {
        let mut conn = shared.pool.get()?;
        anyhow::Ok(builds::select(
            &mut conn,
            &selection.ids,
            &selection.version_ids,
            username.as_deref(),
        )?)
    })
    .await?
    .map_err(server_error)?;
    Ok(builds::run(data, action, targets).await)
}

/// Run an action on builds, or on all builds of versions. Developers can only
/// reach packages they maintain. Responds with the outcome for each build.
#[post("/build/action/{action}")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN", "DEVELOPER")]
pub async fn run_action(
    path: web::Path<Action>,
    selection: web::Json<Selection>,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let outcomes = run(path.into_inner(), selection.into_inner(), auth, token, data).await?;
    Ok(HttpResponse::Ok().json(outcomes))
}

#[derive(Deserialize)]
pub struct BuildActive {
    id: DbId,
    active: bool,
}

/// Switch a single build on or off
#[put("/build/active")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN", "DEVELOPER")]
pub async fn active(
    body: web::Json<BuildActive>,
    auth: AuthDetails,
    token: BearerAuth,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let action = if body.active {
        Action::Activate
    } else {
        Action::Deactivate
    };
    let selection = Selection {
        ids: vec![body.id],
        version_ids: Vec::new(),
    };
    match run(action, selection, auth, token, data).await?.pop() {
        None => Err(error::ErrorNotFound("build not found")),
        Some(outcome) if outcome.status == "ok" => {
            Ok(HttpResponse::Ok().json(serde_json::json!({ "id": body.id, "active": body.active })))
        }
        Some(outcome) => Ok(HttpResponse::Conflict().json(outcome)),
    }
}

#[delete("/build")]
#[has_any_role("ADMIN")]
pub async fn delete(body: web::Json<utils::IdType>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Build(body.id))
        .await
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/build/{id}")]
#[has_any_role("ADMIN")]
pub async fn delete_id(id: web::Path<DbId>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Build(*id)).await.map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}
