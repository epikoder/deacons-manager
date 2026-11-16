use salvo::{
    affix_state,
    http::{header, Method, StatusCode},
    prelude::*,
};

use crate::{auth, modules, state::AppState};

/// CORS: the dashboard's own origins may call the API (the token travels in a
/// header, never a cookie); the public store endpoints answer any origin.
#[handler]
async fn cors(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    let state = crate::state::app(depot).clone();
    let public = req.uri().path().starts_with("/public/");
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(|s| s.trim_end_matches('/').to_string());
    let allow = if public {
        Some("*".to_string())
    } else {
        origin.filter(|o| state.cfg.cors_origins.iter().any(|a| a == o))
    };
    if let Some(a) = allow {
        let _ = res.add_header(header::ACCESS_CONTROL_ALLOW_ORIGIN, a, true);
        let _ = res.add_header(header::VARY, "Origin", false);
        let _ = res.add_header(header::ACCESS_CONTROL_ALLOW_HEADERS, if public { "Content-Type" } else { "Authorization, Content-Type" }, true);
        let _ = res.add_header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "Content-Disposition", true);
    }
    if req.method() == Method::OPTIONS {
        let _ = res.add_header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, PUT, PATCH, DELETE, OPTIONS", true);
        let _ = res.add_header(header::ACCESS_CONTROL_MAX_AGE, "86400", true);
        res.status_code(StatusCode::NO_CONTENT);
        ctrl.skip_rest();
    }
}

#[handler]
async fn health() -> &'static str {
    "ok"
}

pub fn router(state: AppState) -> Service {
    let office = Router::with_path("api").hoop(auth::authenticate).hoop(auth::authorize_office).push(modules::office_router());
    let agent = Router::with_path("agent").hoop(auth::authenticate).hoop(auth::only_agents).push(modules::agent_portal::router());
    let affiliate = Router::with_path("affiliate").hoop(auth::authenticate).hoop(auth::only_affiliates).push(modules::affiliate_portal::router());
    let session = Router::with_path("auth")
        .push(Router::with_path("login").post(auth::handlers::login))
        .push(Router::with_path("refresh").post(auth::handlers::refresh_token))
        .push(
            Router::new()
                .hoop(auth::authenticate)
                .push(Router::with_path("logout").post(auth::handlers::logout))
                .push(Router::with_path("me").get(auth::handlers::me))
                .push(Router::with_path("password").post(auth::handlers::change_password)),
        );
    let root = Router::new()
        .push(Router::with_path("health").get(health))
        .push(session)
        .push(Router::with_path("public").push(modules::public::router()))
        .push(office)
        .push(agent)
        .push(affiliate);
    // The domain gate comes first after the logger: a domain pointed at this system gets its store page, everything else routes on.
    Service::new(root).hoop(affix_state::inject(state)).hoop(cors).hoop(Logger::new()).hoop(crate::edge::gate)
}
