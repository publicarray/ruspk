use crate::AppData;
use crate::api::{insert_error, server_error};
use crate::schema::service;
use actix_web::{Error, HttpResponse, error, post, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;
use diesel::prelude::*;
use diesel::result::{DatabaseErrorKind::UniqueViolation, Error::DatabaseError};

#[derive(Deserialize)]
pub struct NewService {
    code: String,
}

/// Add a service that packages can depend on with `install_dep_services`
#[post("/service")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(body: web::Json<NewService>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let code = body.into_inner().code;
    // packages list them separated by spaces
    if code.is_empty() || code.chars().count() > 30 || code.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err(error::ErrorUnprocessableEntity(
            "The code needs 1 to 30 characters without spaces.",
        ));
    }
    let row: (i32, String) = web::block(move || {
        let conn = &mut *data.pool.get()?;
        let mut insert = || {
            diesel::insert_into(service::table)
                .values(service::code.eq(&code))
                .get_result(conn)
        };
        let mut result = insert();
        // services added by hand may use ids that the sequence has not reached yet
        for _ in 0..20 {
            match &result {
                Err(DatabaseError(UniqueViolation, info)) if info.constraint_name() == Some("service_pkey") => {
                    result = insert()
                }
                _ => break,
            }
        }
        anyhow::Ok(result)
    })
    .await?
    .map_err(server_error)?
    .map_err(insert_error)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "id": row.0, "code": row.1 })))
}
