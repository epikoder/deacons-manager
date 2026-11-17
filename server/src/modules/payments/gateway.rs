//! Paystack, as far as turning in money needs it: start a payment on the server (the secret key never leaves it),
//! check what became of it, and know that a webhook really came from Paystack. Amounts here are kobo, the unit
//! Paystack uses; everywhere else in the system money is whole naira.

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha512;

use crate::{error::ApiError, state::AppState};

pub struct Init {
    pub access_code: String,
}

#[derive(Debug, Clone)]
pub struct Verified {
    /// success, failed, abandoned, pending, ongoing, reversed...
    pub status: String,
    pub amount_kobo: i64,
    pub currency: String,
    pub id: Option<i64>,
    pub channel: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    pub gateway_response: String,
    pub fees_kobo: Option<i64>,
}

fn secret(state: &AppState) -> Result<&str, ApiError> {
    if state.cfg.paystack.enabled() {
        Ok(&state.cfg.paystack.secret_key)
    } else {
        Err(ApiError::unavailable("online payment isn't set up yet"))
    }
}

fn unreachable_(e: impl std::fmt::Display) -> ApiError {
    tracing::warn!(error = %e, "paystack couldn't be reached");
    ApiError::unavailable("couldn't reach Paystack just now, try again in a moment")
}

/// Asks Paystack to open a payment under our own reference.
pub async fn initialize(state: &AppState, email: &str, amount_kobo: i64, reference: &str, metadata: Value) -> Result<Init, ApiError> {
    let key = secret(state)?;
    let res = state
        .http
        .post(format!("{}/transaction/initialize", state.cfg.paystack.base_url))
        .bearer_auth(key)
        .json(&json!({ "email": email, "amount": amount_kobo, "currency": "NGN", "reference": reference, "channels": ["card", "bank", "bank_transfer", "ussd"], "metadata": metadata }))
        .send()
        .await
        .map_err(unreachable_)?;
    let ok = res.status().is_success();
    let body: Value = res.json().await.map_err(unreachable_)?;
    if !ok || body["status"] != true {
        let why = body["message"].as_str().unwrap_or("it was refused");
        tracing::warn!(reason = why, "paystack refused to start a payment");
        return Err(ApiError::unavailable(format!("Paystack couldn't start the payment: {why}")));
    }
    let access_code = body["data"]["access_code"].as_str().unwrap_or_default().to_string();
    if access_code.is_empty() {
        return Err(ApiError::unavailable("Paystack didn't return a checkout code, try again"));
    }
    Ok(Init { access_code })
}

/// What Paystack says became of `reference`. `None` when it has never heard of it (the payment was never opened).
pub async fn verify(state: &AppState, reference: &str) -> Result<Option<Verified>, ApiError> {
    let key = secret(state)?;
    let res = state
        .http
        .get(format!("{}/transaction/verify/{}", state.cfg.paystack.base_url, reference))
        .bearer_auth(key)
        .send()
        .await
        .map_err(unreachable_)?;
    let code = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !code.is_success() || body["status"] != true {
        let msg = body["message"].as_str().unwrap_or_default().to_lowercase();
        if code.as_u16() == 404 || msg.contains("not found") {
            return Ok(None);
        }
        tracing::warn!(status = %code, reason = %msg, "paystack couldn't verify a payment");
        return Err(ApiError::unavailable("Paystack couldn't check that payment just now, try again in a moment"));
    }
    let d = &body["data"];
    Ok(Some(Verified {
        status: d["status"].as_str().unwrap_or_default().to_string(),
        amount_kobo: d["amount"].as_i64().unwrap_or(0),
        currency: d["currency"].as_str().unwrap_or_default().to_string(),
        id: d["id"].as_i64(),
        channel: d["channel"].as_str().map(str::to_string),
        paid_at: d["paid_at"].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|t| t.with_timezone(&Utc)),
        gateway_response: d["gateway_response"].as_str().unwrap_or_default().to_string(),
        fees_kobo: d["fees"].as_i64(),
    }))
}

/// Whether `signature` (hex, from the `x-paystack-signature` header) is the HMAC-SHA512 of the raw `body` under our secret key.
pub fn signature_ok(secret: &str, body: &[u8], signature: &str) -> bool {
    let Ok(sig) = hex::decode(signature.trim()) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha512>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&sig).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        // HMAC-SHA512 of the body under the key, computed independently.
        let body = br#"{"event":"charge.success","data":{"reference":"DCN-abc"}}"#;
        let good = "bd460c69b6f7db809327daad12cb4cd95605eb0e50a50e3e0e2274f4e4c90ef1a653b15ba60a3e664ce5beeac8407e8214d4fe8b8352662935f3e44c4b22bdea";
        assert!(signature_ok("sk_test_key", body, good));
        assert!(!signature_ok("sk_test_other", body, good), "another key");
        assert!(!signature_ok("sk_test_key", b"{}", good), "another body");
        assert!(!signature_ok("sk_test_key", body, "nothex"), "not hex");
        assert!(!signature_ok("sk_test_key", body, ""), "empty");
    }
}
