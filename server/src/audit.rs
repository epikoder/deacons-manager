//! The activity log: who did what, to what, when. Writes are best-effort (a
//! failure to log is logged, never turned into a failed request).

use serde_json::Value;
use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct Actor {
    pub kind: &'static str,
    pub id: String,
    pub name: String,
}

impl Actor {
    pub fn system(name: &str) -> Self {
        Self { kind: "system", id: name.to_string(), name: name.to_string() }
    }

    /// A storefront page acting for a customer (placing an order).
    pub fn storefront(slug: &str) -> Self {
        Self { kind: "storefront", id: slug.to_string(), name: slug.to_string() }
    }
}

/// The name a storefront goes by in the log (its slug), or "" when it can't be found.
pub async fn slug_of(db: &PgPool, affiliate: uuid::Uuid) -> String {
    sqlx::query_scalar("SELECT slug FROM affiliates.site WHERE affiliate_id = $1").bind(affiliate).fetch_optional(db).await.ok().flatten().unwrap_or_default()
}

/// A JSON object without its empty (null) entries, so the log shows only what was actually sent.
pub fn compact(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, x)| !x.is_null()).collect()),
        o => o,
    }
}

pub async fn log(db: &PgPool, actor: &Actor, action: &str, entity: &str, entity_id: &str, detail: Value) {
    let r = sqlx::query("INSERT INTO server.audit (actor_kind, actor_id, actor_name, action, entity, entity_id, detail) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(actor.kind)
        .bind(&actor.id)
        .bind(&actor.name)
        .bind(action)
        .bind(entity)
        .bind(entity_id)
        .bind(detail)
        .execute(db)
        .await;
    if let Err(e) = r {
        tracing::error!(error = ?e, action, entity, "couldn't write the audit log");
    }
}
