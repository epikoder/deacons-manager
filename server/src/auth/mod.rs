//! Who is calling. Three kinds of sign-in, each with its own scope:
//!
//! * **office**: an `auth.users` login with a role (`rbac`); every request is
//!   checked against the role's permissions by path (`perms::area_of`).
//! * **agent**: a delivery agent; sees only their own orders and stock.
//! * **affiliate**: a reseller; sees only their own orders and storefront.
//!
//! An access token names a session; revoking or expiring the session ends the
//! sign-in at once. Refresh tokens are opaque, rotated on use and stored hashed.

use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    audit::Actor,
    error::ApiError,
    perms,
    state::{app, AppState},
    util,
};

pub mod handlers;

pub const ACCESS_HOURS: i64 = 8;
pub const REFRESH_DAYS: i64 = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// The principal's id (an `auth.users` id, an agent id or an affiliate account id).
    pub sub: String,
    /// The session this token belongs to.
    pub sid: String,
    pub kind: String,
    pub iat: i64,
    pub exp: i64,
}

pub fn sign(secret: &str, claims: &Claims) -> anyhow::Result<String> {
    Ok(encode(&Header::new(Algorithm::HS256), claims, &EncodingKey::from_secret(secret.as_bytes()))?)
}

pub fn verify(secret: &str, token: &str) -> Option<Claims> {
    let mut v = Validation::new(Algorithm::HS256);
    v.leeway = 5;
    decode::<Claims>(token, &DecodingKey::from_secret(secret.as_bytes()), &v).ok().map(|d| d.claims)
}

#[derive(Debug, Serialize)]
pub struct TokenPair {
    pub access: String,
    pub refresh: String,
    pub expires_in: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Office,
    Agent,
    Affiliate,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Office => "office",
            Kind::Agent => "agent",
            Kind::Affiliate => "affiliate",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "office" => Some(Kind::Office),
            "agent" => Some(Kind::Agent),
            "affiliate" => Some(Kind::Affiliate),
            _ => None,
        }
    }
}

/// Starts a session and returns its tokens.
pub async fn start_session(state: &AppState, kind: Kind, principal: Uuid, user_agent: &str) -> Result<TokenPair, ApiError> {
    let refresh = util::random_token(48);
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO server.session (kind, principal_id, refresh_hash, user_agent, expires_at) VALUES ($1, $2, $3, $4, now() + make_interval(days => $5)) RETURNING id",
    )
    .bind(kind.as_str())
    .bind(principal)
    .bind(util::sha256_hex(&refresh))
    .bind(user_agent.chars().take(200).collect::<String>())
    .bind(REFRESH_DAYS as i32)
    .fetch_one(&state.db)
    .await?;
    Ok(TokenPair { access: access_token(state, kind, principal, session)?, refresh, expires_in: ACCESS_HOURS * 3600 })
}

fn access_token(state: &AppState, kind: Kind, principal: Uuid, session: Uuid) -> Result<String, ApiError> {
    let now = Utc::now();
    let claims = Claims {
        sub: principal.to_string(),
        sid: session.to_string(),
        kind: kind.as_str().into(),
        iat: now.timestamp(),
        exp: (now + Duration::hours(ACCESS_HOURS)).timestamp(),
    };
    sign(&state.cfg.jwt_secret, &claims).map_err(ApiError::internal)
}

#[derive(FromRow)]
struct SessionRow {
    id: Uuid,
    kind: String,
    principal_id: Uuid,
}

/// Swaps a refresh token for a new pair (and retires the old refresh token).
pub async fn refresh(state: &AppState, refresh_token: &str) -> Result<(Kind, Uuid, TokenPair), ApiError> {
    let hash = util::sha256_hex(refresh_token);
    let next = util::random_token(48);
    let row: Option<SessionRow> = sqlx::query_as(
        "UPDATE server.session SET refresh_hash = $2, expires_at = now() + make_interval(days => $3)
         WHERE refresh_hash = $1 AND revoked_at IS NULL AND expires_at > now() RETURNING id, kind, principal_id",
    )
    .bind(&hash)
    .bind(util::sha256_hex(&next))
    .bind(REFRESH_DAYS as i32)
    .fetch_optional(&state.db)
    .await?;
    let Some(row) = row else {
        return Err(ApiError::unauthorized("your session has ended, sign in again"));
    };
    let kind = Kind::parse(&row.kind).ok_or_else(|| ApiError::unauthorized("your session has ended, sign in again"))?;
    // The person must still be allowed in.
    load_principal(&state.db, kind, row.principal_id, row.id).await?;
    let access = access_token(state, kind, row.principal_id, row.id)?;
    Ok((kind, row.principal_id, TokenPair { access, refresh: next, expires_in: ACCESS_HOURS * 3600 }))
}

pub async fn end_session(db: &PgPool, session: Uuid) {
    let _ = sqlx::query("UPDATE server.session SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL").bind(session).execute(db).await;
}

/// Ends every sign-in of a person (a password reset, a disabled account).
pub async fn end_all_sessions(db: &PgPool, kind: Kind, principal: Uuid) {
    let _ = sqlx::query("UPDATE server.session SET revoked_at = now() WHERE kind = $1 AND principal_id = $2 AND revoked_at IS NULL")
        .bind(kind.as_str())
        .bind(principal)
        .execute(db)
        .await;
}

// ── Principals ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct Office {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub role: String,
    pub role_label: String,
    pub permissions: Vec<String>,
    #[serde(skip)]
    pub session: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentP {
    pub agent_id: Uuid,
    pub email: String,
    pub name: String,
    pub state: String,
    #[serde(skip)]
    pub session: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct AffiliateP {
    pub account_id: Uuid,
    pub affiliate_id: Uuid,
    pub email: String,
    pub name: String,
    pub affiliate_name: String,
    /// The order sources that are theirs.
    pub sources: Vec<String>,
    #[serde(skip)]
    pub session: Uuid,
}

#[derive(Debug, Clone)]
pub enum Principal {
    Office(Office),
    Agent(AgentP),
    Affiliate(AffiliateP),
}

impl Principal {
    pub fn kind(&self) -> Kind {
        match self {
            Principal::Office(_) => Kind::Office,
            Principal::Agent(_) => Kind::Agent,
            Principal::Affiliate(_) => Kind::Affiliate,
        }
    }

    pub fn session(&self) -> Uuid {
        match self {
            Principal::Office(p) => p.session,
            Principal::Agent(p) => p.session,
            Principal::Affiliate(p) => p.session,
        }
    }

    pub fn actor(&self) -> Actor {
        match self {
            Principal::Office(p) => Actor { kind: "office", id: p.id.to_string(), name: p.name.clone() },
            Principal::Agent(p) => Actor { kind: "agent", id: p.agent_id.to_string(), name: p.name.clone() },
            Principal::Affiliate(p) => Actor { kind: "affiliate", id: p.account_id.to_string(), name: p.name.clone() },
        }
    }
}

#[derive(FromRow)]
struct OfficeRow {
    id: Uuid,
    email: String,
    fname: Option<String>,
    lname: Option<String>,
    role_name: Option<String>,
    role_label: Option<String>,
    permissions: Option<Vec<String>>,
}

pub fn display_name(fname: &Option<String>, lname: &Option<String>, fallback: &str) -> String {
    let n = [fname.as_deref().unwrap_or(""), lname.as_deref().unwrap_or("")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        fallback.to_string()
    } else {
        n
    }
}

/// Loads who a token or session stands for, refusing anyone who is no longer
/// allowed in (removed, disabled, no role).
pub async fn load_principal(db: &PgPool, kind: Kind, id: Uuid, session: Uuid) -> Result<Principal, ApiError> {
    let gone = || ApiError::unauthorized("your session has ended, sign in again");
    match kind {
        Kind::Office => {
            let r: Option<OfficeRow> = sqlx::query_as(
                "SELECT u.id, u.email, u.user_raw_meta_data->>'fname' AS fname, u.user_raw_meta_data->>'lname' AS lname,
                        r.name AS role_name, r.label AS role_label, r.permissions
                 FROM auth.users u LEFT JOIN rbac.member m ON m.user_id = u.id LEFT JOIN rbac.role r ON r.id = m.role_id
                 WHERE u.id = $1 AND u.deleted_at IS NULL",
            )
            .bind(id)
            .fetch_optional(db)
            .await?;
            let r = r.ok_or_else(gone)?;
            let (Some(role), Some(label), Some(permissions)) = (r.role_name, r.role_label, r.permissions) else {
                return Err(ApiError::forbidden("your account has no role yet; ask an owner to give you one"));
            };
            let name = display_name(&r.fname, &r.lname, &r.email);
            Ok(Principal::Office(Office { id: r.id, email: r.email, name, role, role_label: label, permissions, session }))
        }
        Kind::Agent => {
            let r: Option<(Uuid, String, String, String, String)> = sqlx::query_as(
                "SELECT a.id, c.email, a.fullname, a.state, c.status FROM stock.agent_account c JOIN public.agents a ON a.id = c.agent_id WHERE a.id = $1",
            )
            .bind(id)
            .fetch_optional(db)
            .await?;
            let (agent_id, email, name, state, status) = r.ok_or_else(gone)?;
            if status != "active" {
                return Err(ApiError::forbidden("this account has been disabled"));
            }
            Ok(Principal::Agent(AgentP { agent_id, email, name, state, session }))
        }
        Kind::Affiliate => {
            let r: Option<(Uuid, Uuid, String, String, String, String, Vec<String>)> = sqlx::query_as(
                "SELECT c.id, c.affiliate_id, c.email, c.full_name, c.status, a.fullname, a.source_list
                 FROM affiliates.account c JOIN public.affiliates a ON a.id = c.affiliate_id WHERE c.id = $1",
            )
            .bind(id)
            .fetch_optional(db)
            .await?;
            let (account_id, affiliate_id, email, full_name, status, affiliate_name, sources) = r.ok_or_else(gone)?;
            if status != "active" {
                return Err(ApiError::forbidden("this account has been disabled"));
            }
            let name = if full_name.is_empty() { affiliate_name.clone() } else { full_name };
            Ok(Principal::Affiliate(AffiliateP { account_id, affiliate_id, email, name, affiliate_name, sources, session }))
        }
    }
}

// ── Hoops ───────────────────────────────────────────────────────────────────

const PRINCIPAL: &str = "principal";

fn bearer(req: &Request) -> Option<&str> {
    let h = req.headers().get("authorization")?.to_str().ok()?;
    let t = h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer "))?.trim();
    (!t.is_empty()).then_some(t)
}

async fn reject(e: ApiError, req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    ctrl.skip_rest();
    e.write(req, depot, res).await;
}

/// Reads the bearer token, checks the session and puts the principal in the depot.
#[handler]
pub async fn authenticate(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    let state = app(depot).clone();
    let Some(token) = bearer(req) else {
        return reject(ApiError::unauthorized("sign in to continue"), req, depot, res, ctrl).await;
    };
    let Some(claims) = verify(&state.cfg.jwt_secret, token) else {
        return reject(ApiError::unauthorized("your session has ended, sign in again"), req, depot, res, ctrl).await;
    };
    let (Some(kind), Ok(sub), Ok(sid)) = (Kind::parse(&claims.kind), Uuid::parse_str(&claims.sub), Uuid::parse_str(&claims.sid)) else {
        return reject(ApiError::unauthorized("your session has ended, sign in again"), req, depot, res, ctrl).await;
    };
    let live: Result<Option<i32>, sqlx::Error> = sqlx::query_scalar("SELECT 1 FROM server.session WHERE id = $1 AND kind = $2 AND principal_id = $3 AND revoked_at IS NULL AND expires_at > now()")
        .bind(sid)
        .bind(kind.as_str())
        .bind(sub)
        .fetch_optional(&state.db)
        .await;
    match live {
        Ok(Some(_)) => {}
        Ok(None) => return reject(ApiError::unauthorized("your session has ended, sign in again"), req, depot, res, ctrl).await,
        Err(e) => return reject(ApiError::from(e), req, depot, res, ctrl).await,
    }
    match load_principal(&state.db, kind, sub, sid).await {
        Ok(p) => depot.insert(PRINCIPAL, p),
        Err(e) => return reject(e, req, depot, res, ctrl).await,
    };
}

pub fn principal(depot: &Depot) -> Result<&Principal, ApiError> {
    depot.get::<Principal>(PRINCIPAL).map_err(|_| ApiError::unauthorized("sign in to continue"))
}

pub fn office(depot: &Depot) -> Result<&Office, ApiError> {
    match principal(depot)? {
        Principal::Office(o) => Ok(o),
        _ => Err(ApiError::forbidden("this is for the office")),
    }
}

pub fn agent(depot: &Depot) -> Result<&AgentP, ApiError> {
    match principal(depot)? {
        Principal::Agent(a) => Ok(a),
        _ => Err(ApiError::forbidden("this is for agents")),
    }
}

pub fn affiliate(depot: &Depot) -> Result<&AffiliateP, ApiError> {
    match principal(depot)? {
        Principal::Affiliate(a) => Ok(a),
        _ => Err(ApiError::forbidden("this is for affiliates")),
    }
}

/// Only office users reach `/api`, and only for the areas their role grants.
#[handler]
pub async fn authorize_office(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    let o = match office(depot) {
        Ok(o) => o.clone(),
        Err(e) => return reject(e, req, depot, res, ctrl).await,
    };
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let allowed = match perms::area_of(&method, &path) {
        Some((area, write)) => perms::allows(&o.permissions, area, write),
        None => perms::is_owner(&o.permissions),
    };
    if !allowed {
        let need = perms::area_of(&method, &path).map(|(a, w)| format!("{a}.{}", if w { "write" } else { "read" })).unwrap_or_else(|| "owner".into());
        return reject(ApiError::forbidden(format!("your role ({}) can't do that: it needs {need}", o.role_label)), req, depot, res, ctrl).await;
    }
}

/// Only for handlers that are owner-only whatever the area (passwords, roles).
pub fn require_owner(depot: &Depot) -> Result<&Office, ApiError> {
    let o = office(depot)?;
    if perms::is_owner(&o.permissions) {
        Ok(o)
    } else {
        Err(ApiError::forbidden("only an owner can do that"))
    }
}

#[handler]
pub async fn only_agents(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    if let Err(e) = agent(depot) {
        reject(e, req, depot, res, ctrl).await;
    }
}

#[handler]
pub async fn only_affiliates(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    if let Err(e) = affiliate(depot) {
        reject(e, req, depot, res, ctrl).await;
    }
}
