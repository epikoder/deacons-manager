//! The API, one module per area. `office_router` is everything under `/api`
//! (checked against the signed-in user's role); the agent and affiliate portals
//! and the public routes are separate.

use salvo::Router;

pub mod affiliate_portal;
pub mod affiliates;
pub mod agent_portal;
pub mod agents;
pub mod audit_log;
pub mod exports;
pub mod health;
pub mod orders;
pub mod overview;
pub mod payments;
pub mod public;
pub mod settings;
pub mod stock;
pub mod storefront;
pub mod sync;
pub mod team;

pub fn office_router() -> Router {
    Router::new()
        .push(Router::with_path("overview").push(overview::router()))
        .push(Router::with_path("orders").push(orders::router()))
        .push(Router::with_path("subjects").get(orders::subjects))
        .push(Router::with_path("agents").push(agents::router()))
        .push(Router::with_path("stock").push(stock::router()))
        .push(Router::with_path("payments").push(payments::router()))
        .push(Router::with_path("affiliates").push(affiliates::router()))
        .push(Router::with_path("storefront").push(storefront::router()))
        .push(Router::with_path("exports").push(exports::router()))
        .push(Router::with_path("settings").push(settings::router()))
        .push(Router::with_path("sources").push(settings::sources_router()))
        .push(Router::with_path("audit").push(audit_log::router()))
        .push(Router::with_path("team").push(team::router()))
}
