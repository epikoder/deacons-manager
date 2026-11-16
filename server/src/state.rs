use std::{collections::HashMap, ops::Deref, sync::{Arc, Mutex}, time::{Duration, Instant}};

use salvo::Depot;
use sqlx::PgPool;

use crate::{config::Config, storage::Storage};

pub struct Inner {
    pub db: PgPool,
    pub cfg: Config,
    pub storage: Storage,
    pub http: reqwest::Client,
    pub hosted: Mutex<crate::edge::HostedCache>,
    limiter: Mutex<HashMap<String, (u32, Instant)>>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(db: PgPool, cfg: Config, storage: Storage) -> Self {
        Self(Arc::new(Inner { db, cfg, storage, http: reqwest::Client::builder().timeout(Duration::from_secs(25)).build().expect("http client"), limiter: Mutex::new(HashMap::new()), hosted: Mutex::new(Default::default()) }))
    }
}

impl Inner {
    /// Counts an attempt under `key` and says whether it is still within `max`
    /// per `window` (login guessing, public order spam).
    pub fn allow(&self, key: &str, max: u32, window: Duration) -> bool {
        let mut m = self.limiter.lock().unwrap();
        let now = Instant::now();
        if m.len() > 5000 {
            m.retain(|_, (_, at)| now.duration_since(*at) < window);
        }
        let e = m.entry(key.to_string()).or_insert((0, now));
        if now.duration_since(e.1) >= window {
            *e = (0, now);
        }
        e.0 += 1;
        e.0 <= max
    }
}

/// The state injected by the router.
pub fn app(depot: &Depot) -> &AppState {
    depot.obtain::<AppState>().expect("AppState is injected by the router")
}
