//! The envelope every response uses: `{"status":"success","data":…}` or
//! `{"status":"failed","error":{"name":…,"message":…}}`, plus file downloads.

use salvo::{
    async_trait,
    http::{header, StatusCode},
    prelude::*,
};
use serde::Serialize;
use serde_json::{json, Value};

enum Body {
    Json(Value),
    File { content_type: String, filename: String, bytes: Vec<u8> },
}

pub struct Reply {
    status: StatusCode,
    body: Body,
}

pub type Res = Result<Reply, ApiError>;

impl Reply {
    pub fn ok<T: Serialize>(data: T) -> Self {
        Self { status: StatusCode::OK, body: Body::Json(json!({ "status": "success", "data": data })) }
    }

    /// Success with nothing to return.
    pub fn done() -> Self {
        Self { status: StatusCode::OK, body: Body::Json(json!({ "status": "success" })) }
    }

    /// A CSV the browser downloads under `filename`.
    pub fn csv(filename: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            status: StatusCode::OK,
            body: Body::File { content_type: "text/csv; charset=utf-8".into(), filename: filename.into(), bytes },
        }
    }

    fn fail(status: StatusCode, name: &str, message: &str) -> Self {
        Self {
            status,
            body: Body::Json(json!({ "status": "failed", "error": { "name": name, "message": message } })),
        }
    }
}

#[async_trait]
impl Writer for Reply {
    async fn write(self, _req: &mut Request, _depot: &mut Depot, res: &mut Response) {
        res.status_code(self.status);
        match self.body {
            Body::Json(v) => res.render(Json(v)),
            Body::File { content_type, filename, bytes } => {
                let safe: String = filename.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
                let _ = res.add_header(header::CONTENT_TYPE, content_type, true);
                let _ = res.add_header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{safe}\""), true);
                let _ = res.add_header(header::CACHE_CONTROL, "no-store", true);
                let _ = res.write_body(bytes);
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    TooMany(String),
    /// Something we depend on (the payment gateway) can't be reached or isn't set up.
    #[error("{0}")]
    Unavailable(String),
    #[error("internal: {0}")]
    Internal(String),
}

impl ApiError {
    pub fn bad(m: impl Into<String>) -> Self {
        Self::BadRequest(m.into())
    }
    pub fn not_found(m: impl Into<String>) -> Self {
        Self::NotFound(m.into())
    }
    pub fn forbidden(m: impl Into<String>) -> Self {
        Self::Forbidden(m.into())
    }
    pub fn conflict(m: impl Into<String>) -> Self {
        Self::Conflict(m.into())
    }
    pub fn unauthorized(m: impl Into<String>) -> Self {
        Self::Unauthorized(m.into())
    }
    pub fn unavailable(m: impl Into<String>) -> Self {
        Self::Unavailable(m.into())
    }
    pub fn internal(e: impl std::fmt::Debug) -> Self {
        tracing::error!(error = ?e, "handler failed");
        Self::Internal("something went wrong".into())
    }

    fn parts(&self) -> (StatusCode, &'static str, String) {
        match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, "BadRequest", m.clone()),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "Unauthorized", m.clone()),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, "Forbidden", m.clone()),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, "NotFound", m.clone()),
            Self::Conflict(m) => (StatusCode::CONFLICT, "Conflict", m.clone()),
            Self::TooMany(m) => (StatusCode::TOO_MANY_REQUESTS, "TooManyRequests", m.clone()),
            Self::Unavailable(m) => (StatusCode::SERVICE_UNAVAILABLE, "ServiceUnavailable", m.clone()),
            Self::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, "InternalServerError", m.clone()),
        }
    }
}

#[async_trait]
impl Writer for ApiError {
    async fn write(self, req: &mut Request, depot: &mut Depot, res: &mut Response) {
        let (status, name, message) = self.parts();
        Reply::fail(status, name, &message).write(req, depot, res).await;
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::RowNotFound = e {
            return Self::NotFound("not found".into());
        }
        if let Some(db) = e.as_database_error() {
            match db.code().as_deref() {
                Some("23505") => return Self::Conflict("that already exists".into()),
                Some("23503") => return Self::BadRequest("that refers to something that doesn't exist".into()),
                Some("23514") => return Self::BadRequest(db.message().to_string()),
                // Raised on purpose by our SQL (RAISE EXCEPTION ... USING ERRCODE = 'P0001').
                Some("P0001") => return Self::BadRequest(db.message().to_string()),
                _ => {}
            }
        }
        Self::internal(e)
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self::internal(e)
    }
}

impl From<salvo::http::ParseError> for ApiError {
    fn from(_: salvo::http::ParseError) -> Self {
        Self::BadRequest("the request couldn't be read".into())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        Self::BadRequest(format!("the request couldn't be read: {e}"))
    }
}
