use anyhow::Result;
use prep50_books::{app, config::Config, db, modules::sync, state::AppState, storage::Storage};
use salvo::{conn::TcpListener, Listener, Server};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    // reqwest and S3 signing need a process-wide TLS provider.
    let _ = rustls::crypto::ring::default_provider().install_default();
    // Settings come from the environment; a `.env` file (in the working directory or beside the binary) fills in
    // what the environment doesn't already set, so a service started by systemd or by hand needs no wrapper.
    if dotenvy::dotenv().is_err() {
        if let Some(beside) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(".env"))) {
            let _ = dotenvy::from_path(beside);
        }
    }
    let cfg = Config::from_env()?;
    let pool = db::connect(&cfg.database_url).await?;

    // `deacons-server migrate` applies the server's migrations and exits.
    // `deacons-server owner` creates an owner (see modules::team::cli).
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("migrate") => {
            let done = db::migrate(&pool).await?;
            println!(
                "{}",
                if done.is_empty() {
                    "nothing to apply".into()
                } else {
                    format!("applied: {}", done.join(", "))
                }
            );
            return Ok(());
        }
        Some("owner") => return prep50_books::modules::team::cli::owner(&pool, &args[1..]).await,
        Some("reset-password") => {
            return prep50_books::modules::team::cli::reset_password(&pool, &args[1..]).await
        }
        Some("mark-paid") => {
            return prep50_books::modules::payments::cli::mark_all_paid(&pool, &args[1..]).await
        }
        Some(other) => anyhow::bail!(
            "unknown command {other:?} (try: migrate, owner, reset-password, mark-paid)"
        ),
        None => {}
    }

    // The server never migrates on its own: run `deacons-server migrate` first.
    let storage = Storage::from_config(&cfg.s3)?;
    let bind = cfg.bind.clone();
    let sync_on = cfg.sync_enabled;
    let state = AppState::new(pool, cfg, storage);
    if sync_on {
        tokio::spawn(sync::run(state.clone()));
        tokio::spawn(prep50_books::modules::health::run(state.clone()));
    }
    if state.cfg.paystack.enabled() {
        tokio::spawn(prep50_books::modules::payments::run(state.clone()));
    }
    let service = app::router(state);
    tracing::info!("listening on {bind}");
    Server::new(TcpListener::new(bind).bind().await)
        .serve(service)
        .await;
    Ok(())
}
