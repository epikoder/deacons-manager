//! Affiliates: the resellers whose sites bring in orders. A person's record
//! lists the order sources that are theirs; their storefront (if any) and
//! dashboard logins hang off it. Earnings follow the one formula in the
//! database (`affiliate_order_earning`): paid, less books, office cut and delivery.

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    audit, auth,
    auth::{end_all_sessions, Kind},
    error::{ApiError, Reply, Res},
    rules,
    state::app,
    util,
};

pub fn router() -> Router {
    Router::new()
        .get(list)
        .post(create)
        .push(Router::with_path("{id}").get(show).put(update).delete(remove))
        .push(Router::with_path("{id}/accounts").post(create_account))
        .push(Router::with_path("accounts/{account_id}/status").post(account_status))
        .push(Router::with_path("accounts/{account_id}/reset-password").post(account_reset_password))
}

#[derive(Serialize, FromRow)]
struct AffiliateRow {
    id: Uuid,
    fullname: String,
    phone: String,
    email: Option<String>,
    source_list: Vec<String>,
    slug: Option<String>,
    site_status: Option<String>,
    orders: i64,
    delivered: i64,
    earned: i64,
    accounts: i64,
}

#[handler]
async fn list(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let q = req.query::<String>("q").unwrap_or_default();
    let rows: Vec<AffiliateRow> = sqlx::query_as(
        "SELECT a.id, a.fullname, a.phone, a.email, coalesce(a.source_list, '{}') AS source_list, s.slug, s.status AS site_status,
            (SELECT count(*) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.archived_on IS NULL) AS orders,
            (SELECT count(*) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.delivery_status = 'delivered') AS delivered,
            coalesce((SELECT sum(public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost)) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.delivery_status = 'delivered'), 0)::bigint AS earned,
            (SELECT count(*) FROM affiliates.account c WHERE c.affiliate_id = a.id) AS accounts
         FROM public.affiliates a LEFT JOIN affiliates.site s ON s.affiliate_id = a.id
         WHERE $1 = '' OR a.fullname ILIKE '%' || $1 || '%' OR a.email ILIKE '%' || $1 || '%' OR a.phone LIKE '%' || $1 || '%' OR s.slug ILIKE '%' || $1 || '%'
         ORDER BY lower(a.fullname)",
    )
    .bind(q.trim())
    .fetch_all(&state.db)
    .await?;
    Ok(Reply::ok(rows))
}

/// Order figures for a set of sources: totals, twelve months, states, newest orders.
pub async fn figures(db: &PgPool, sources: &[String]) -> Result<Value, ApiError> {
    let totals: Value = sqlx::query_scalar(
        "SELECT row_to_json(t)::jsonb FROM (SELECT
            count(*) AS orders,
            count(*) FILTER (WHERE coalesce(delivery_status,'pending') = 'pending') AS pending,
            count(*) FILTER (WHERE delivery_status = 'delivered') AS delivered,
            count(*) FILTER (WHERE delivery_status = 'failed') AS failed,
            coalesce(sum(order_amount) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS revenue,
            coalesce(sum(public.affiliate_order_earning(order_amount, books, office_charge, delivery_cost)) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS earned,
            -- What the affiliate stands to earn on orders still out, worked out like `earned` (delivery isn't known until it is
            -- delivered, so it is an estimate), and not what customers will pay, so the two figures are comparable.
            coalesce(sum(public.affiliate_order_earning(order_amount, books, office_charge, delivery_cost)) FILTER (WHERE coalesce(delivery_status,'pending') = 'pending'), 0)::bigint AS outstanding,
            coalesce(sum(order_amount) FILTER (WHERE coalesce(delivery_status,'pending') = 'pending'), 0)::bigint AS pending_amount
          FROM public.orders WHERE source ILIKE ANY ($1) AND archived_on IS NULL) t",
    )
    .bind(sources)
    .fetch_one(db)
    .await?;
    let months: Value = sqlx::query_scalar(
        "SELECT coalesce(json_agg(t ORDER BY t.month), '[]'::json)::jsonb FROM (
           SELECT to_char(m, 'YYYY-MM') AS month, count(o._id) AS orders, count(o._id) FILTER (WHERE o.delivery_status = 'delivered') AS delivered,
                  coalesce(sum(public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost)) FILTER (WHERE o.delivery_status = 'delivered'), 0)::bigint AS earned
           FROM generate_series(date_trunc('month', now() AT TIME ZONE 'Africa/Lagos') - interval '11 months', date_trunc('month', now() AT TIME ZONE 'Africa/Lagos'), '1 month') m
           LEFT JOIN public.orders o ON date_trunc('month', o.created_at AT TIME ZONE 'Africa/Lagos') = m AND o.source ILIKE ANY ($1) AND o.archived_on IS NULL GROUP BY m) t",
    )
    .bind(sources)
    .fetch_one(db)
    .await?;
    let by_state: Value = sqlx::query_scalar(
        "SELECT coalesce(json_agg(t), '[]'::json)::jsonb FROM (SELECT state, count(*) AS orders, count(*) FILTER (WHERE delivery_status = 'delivered') AS delivered
           FROM public.orders WHERE source ILIKE ANY ($1) AND archived_on IS NULL AND state <> '' GROUP BY state ORDER BY 2 DESC) t",
    )
    .bind(sources)
    .fetch_one(db)
    .await?;
    let mut states = by_state.as_array().cloned().unwrap_or_default();
    for s in states.iter_mut() {
        let r = rules::region_of(s["state"].as_str().unwrap_or(""));
        s["region"] = json!(r);
    }
    Ok(json!({ "totals": totals, "months": months, "states": states }))
}

#[derive(Serialize, FromRow)]
struct AccountRow {
    id: Uuid,
    email: String,
    full_name: String,
    status: String,
    last_login_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[handler]
async fn show(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = aff_id(req)?;
    let person: Option<(Uuid, String, String, Option<String>, Vec<String>)> = sqlx::query_as("SELECT id, fullname, phone, email, coalesce(source_list, '{}') FROM public.affiliates WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    let (id, fullname, phone, email, sources) = person.ok_or_else(|| ApiError::not_found("that affiliate doesn't exist"))?;
    let accounts: Vec<AccountRow> = sqlx::query_as("SELECT id, email, full_name, status, last_login_at FROM affiliates.account WHERE affiliate_id = $1 ORDER BY created_at").bind(id).fetch_all(&state.db).await?;
    let site: Option<Value> = sqlx::query_scalar("SELECT row_to_json(s)::jsonb FROM (SELECT slug, status, whatsapp_phone, theme_id, pixel_id, notes FROM affiliates.site WHERE affiliate_id = $1) s").bind(id).fetch_optional(&state.db).await?;
    let figures = figures(&state.db, &sources).await?;
    Ok(Reply::ok(json!({ "affiliate": { "id": id, "fullname": fullname, "phone": phone, "email": email, "source_list": sources }, "site": site, "accounts": accounts, "figures": figures })))
}

fn aff_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid affiliate id"))
}

#[derive(Deserialize)]
struct Body {
    fullname: String,
    phone: String,
    email: Option<String>,
    source_list: Option<Vec<String>>,
}

struct Clean {
    fullname: String,
    phone: String,
    email: Option<String>,
    sources: Vec<String>,
}

fn clean(b: Body) -> Result<Clean, ApiError> {
    let fullname = b.fullname.trim().to_string();
    if fullname.chars().count() < 2 || fullname.len() > 120 {
        return Err(ApiError::bad("enter the affiliate's name"));
    }
    let phone = util::normalize_phone(&b.phone).ok_or_else(|| ApiError::bad("enter a valid phone number, like 0803 123 4567"))?;
    let email = b.email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty());
    if let Some(e) = &email {
        if !util::valid_email(e) {
            return Err(ApiError::bad("that email address doesn't look right"));
        }
    }
    let mut sources: Vec<String> = Vec::new();
    for s in b.source_list.unwrap_or_default() {
        let s = s.trim().to_string();
        if s.is_empty() || sources.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
            continue;
        }
        if s.len() > 60 {
            return Err(ApiError::bad("a source name is 60 characters at most"));
        }
        sources.push(s);
    }
    Ok(Clean { fullname, phone, email, sources })
}

#[handler]
async fn create(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let c = clean(req.parse_json().await?)?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO public.affiliates (fullname, phone, email, source_list) VALUES ($1,$2,$3,$4) RETURNING id").bind(&c.fullname).bind(&c.phone).bind(&c.email).bind(&c.sources).fetch_one(&state.db).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "create_affiliate", "affiliate", &id.to_string(), json!({ "name": c.fullname })).await;
    Ok(Reply::ok(json!({ "id": id })))
}

#[handler]
async fn update(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = aff_id(req)?;
    let c = clean(req.parse_json().await?)?;
    // Their storefront's own name stays among their sources.
    let n = sqlx::query(
        "UPDATE public.affiliates a SET fullname = $2, phone = $3, email = $4,
            source_list = (SELECT array_agg(DISTINCT x) FROM unnest($5::text[] || coalesce((SELECT ARRAY[slug] FROM affiliates.site WHERE affiliate_id = a.id), '{}')) x)
         WHERE a.id = $1",
    )
    .bind(id)
    .bind(&c.fullname)
    .bind(&c.phone)
    .bind(&c.email)
    .bind(&c.sources)
    .execute(&state.db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that affiliate doesn't exist"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "update_affiliate", "affiliate", &id.to_string(), json!({ "name": c.fullname })).await;
    Ok(Reply::done())
}

#[handler]
async fn remove(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = aff_id(req)?;
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM affiliates.account WHERE affiliate_id = $1").bind(id).fetch_all(&state.db).await?;
    let n = sqlx::query("DELETE FROM public.affiliates WHERE id = $1").bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that affiliate doesn't exist"));
    }
    for a in ids {
        end_all_sessions(&state.db, Kind::Affiliate, a).await;
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "delete_affiliate", "affiliate", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

#[derive(Deserialize)]
struct AccountBody {
    email: String,
    full_name: Option<String>,
    password: Option<String>,
}

#[handler]
async fn create_account(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = aff_id(req)?;
    let b: AccountBody = req.parse_json().await?;
    let email = b.email.trim().to_lowercase();
    if !util::valid_email(&email) {
        return Err(ApiError::bad("enter a valid email address"));
    }
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(10));
    util::check_password_rule(&password).map_err(ApiError::bad)?;
    let account: Uuid = sqlx::query_scalar("INSERT INTO affiliates.account (affiliate_id, email, full_name, password_hash) VALUES ($1,$2,$3,$4) RETURNING id")
        .bind(id)
        .bind(&email)
        .bind(b.full_name.unwrap_or_default().trim())
        .bind(util::hash_password(&password)?)
        .fetch_one(&state.db)
        .await
        .map_err(|e| match ApiError::from(e) {
            ApiError::Conflict(_) => ApiError::conflict("someone else already uses that email"),
            ApiError::BadRequest(_) => ApiError::not_found("that affiliate doesn't exist"),
            o => o,
        })?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "create_affiliate_login", "affiliate", &id.to_string(), json!({ "email": email })).await;
    Ok(Reply::ok(json!({ "id": account, "email": email, "password": password })))
}

fn account_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("account_id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid id"))
}

#[derive(Deserialize)]
struct StatusBody {
    status: String,
}

#[handler]
async fn account_status(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = account_id(req)?;
    let b: StatusBody = req.parse_json().await?;
    if !matches!(b.status.as_str(), "active" | "disabled") {
        return Err(ApiError::bad("status is active or disabled"));
    }
    let n = sqlx::query("UPDATE affiliates.account SET status = $2 WHERE id = $1").bind(id).bind(&b.status).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that login doesn't exist"));
    }
    if b.status == "disabled" {
        end_all_sessions(&state.db, Kind::Affiliate, id).await;
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "affiliate_login_status", "affiliate_account", &id.to_string(), json!({ "status": b.status })).await;
    Ok(Reply::done())
}

#[derive(Deserialize, Default)]
struct PwBody {
    password: Option<String>,
}

#[handler]
async fn account_reset_password(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = account_id(req)?;
    let b: PwBody = req.parse_json().await.unwrap_or_default();
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(10));
    util::check_password_rule(&password).map_err(ApiError::bad)?;
    let n = sqlx::query("UPDATE affiliates.account SET password_hash = $2 WHERE id = $1").bind(id).bind(util::hash_password(&password)?).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that login doesn't exist"));
    }
    end_all_sessions(&state.db, Kind::Affiliate, id).await;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "reset_affiliate_password", "affiliate_account", &id.to_string(), json!({})).await;
    Ok(Reply::ok(json!({ "password": password })))
}
