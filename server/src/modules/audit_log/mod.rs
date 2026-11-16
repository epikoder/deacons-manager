//! Read-only view of the activity log.

use salvo::prelude::*;
use serde::Serialize;
use sqlx::FromRow;

use crate::{
    error::{Reply, Res},
    state::app,
    util::paging,
};

pub fn router() -> Router {
    Router::new().get(list)
}

#[derive(Serialize, FromRow)]
struct Row {
    id: i64,
    at: chrono::DateTime<chrono::Utc>,
    actor_kind: String,
    actor_id: String,
    actor_name: String,
    action: String,
    entity: String,
    entity_id: String,
    detail: serde_json::Value,
}

#[handler]
async fn list(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let entity = req.query::<String>("entity").unwrap_or_default();
    let actor = req.query::<String>("actor").unwrap_or_default();
    let action = req.query::<String>("action").unwrap_or_default();
    let kind = req.query::<String>("kind").unwrap_or_default();
    let (cond, like) = ("($1 = '' OR entity = $1) AND ($2 = '' OR actor_name ILIKE $2 OR actor_id = $2) AND ($3 = '' OR action = $3) AND ($6 = '' OR actor_kind = $6)", format!("%{actor}%"));
    let like = if actor.is_empty() { String::new() } else { like };
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM server.audit WHERE {cond}", cond = cond.replace("$6", "$4"))).bind(&entity).bind(&like).bind(&action).bind(&kind).fetch_one(&state.db).await?;
    let rows: Vec<Row> = sqlx::query_as(&format!("SELECT id, at, actor_kind, actor_id, actor_name, action, entity, entity_id, detail FROM server.audit WHERE {cond} ORDER BY at DESC, id DESC LIMIT $4 OFFSET $5"))
        .bind(&entity)
        .bind(&like)
        .bind(&action)
        .bind(per)
        .bind(offset)
        .bind(&kind)
        .fetch_all(&state.db)
        .await?;
    Ok(Reply::ok(serde_json::json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}
