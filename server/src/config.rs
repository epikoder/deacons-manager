use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    /// Signs access tokens. Required in production.
    pub jwt_secret: String,
    /// Origins allowed to call the API from a browser (the dashboard).
    pub cors_origins: Vec<String>,
    /// Pull orders from the affiliate sites every `sync_interval_secs`.
    /// Where this server is reached from outside, no trailing slash. Storefronts send orders here
    /// (the `api_url` setting overrides it; without either the request's own address is used).
    pub public_url: String,
    pub sync_enabled: bool,
    pub health_interval_secs: u64,
    pub sync_interval_secs: u64,
    pub s3: S3Config,
    pub paystack: PaystackConfig,
}

/// Paystack takes the money agents turn in. The secret key stays on the server; the public key is handed to the
/// browser with each payment. Without a secret key online payment is off (the office can still record payments).
#[derive(Debug, Clone)]
pub struct PaystackConfig {
    pub secret_key: String,
    pub public_key: String,
    /// `https://api.paystack.co`; only a test double replaces it.
    pub base_url: String,
}

impl PaystackConfig {
    pub fn enabled(&self) -> bool {
        !self.secret_key.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// Public address of the bucket, no trailing slash.
    pub public_url: String,
}

fn get(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let jwt_secret = get("JWT_SECRET").unwrap_or_default();
        if jwt_secret.len() < 32 {
            anyhow::bail!("JWT_SECRET must be set to at least 32 characters");
        }
        Ok(Self {
            database_url: get("DATABASE_URL").ok_or_else(|| anyhow::anyhow!("DATABASE_URL is not set"))?,
            bind: get("BIND").unwrap_or_else(|| "127.0.0.1:8090".into()),
            jwt_secret,
            cors_origins: get("CORS_ORIGINS")
                .unwrap_or_else(|| "http://localhost:3000".into())
                .split(',')
                .map(|o| o.trim().trim_end_matches('/').to_string())
                .filter(|o| !o.is_empty())
                .collect(),
            public_url: get("PUBLIC_API_URL").unwrap_or_default().trim_end_matches('/').to_string(),
            sync_enabled: get("SYNC_ENABLED").map(|v| v == "true" || v == "1").unwrap_or(false),
            health_interval_secs: get("HEALTH_INTERVAL_SECS").and_then(|v| v.parse().ok()).unwrap_or(900),
            sync_interval_secs: get("SYNC_INTERVAL_SECS").and_then(|v| v.parse().ok()).unwrap_or(120),
            s3: S3Config {
                endpoint: get("S3_ENDPOINT_URL").unwrap_or_default(),
                bucket: get("S3_BUCKET").unwrap_or_default(),
                access_key: get("S3_ACCESS_KEY").unwrap_or_default(),
                secret_key: get("S3_SECRET_KEY").unwrap_or_default(),
                public_url: get("S3_BUCKET_URL").unwrap_or_default().trim_end_matches('/').to_string(),
            },
            paystack: PaystackConfig {
                secret_key: get("PAYSTACK_SECRET_KEY").unwrap_or_default(),
                public_key: get("PAYSTACK_PUBLIC_KEY").unwrap_or_default(),
                base_url: get("PAYSTACK_BASE_URL").unwrap_or_else(|| "https://api.paystack.co".into()).trim_end_matches('/').to_string(),
            },
        })
    }
}
