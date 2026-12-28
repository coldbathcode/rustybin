//! Rustybin: an HTTP stub service for API and AI gateway demos.
//!
//! Architecture:
//! - [`build_app`] merges every module's `router(&AppState)` (see [`ROUTERS`])
//!   and wraps them in the shared middleware stack.
//! - [`run`] / [`start`] bind the HTTP, HTTPS and gRPC listeners.
//! - [`catalog`] is the single source of truth for routes (landing page,
//!   exports, README); [`openapi`] merges per-module OpenAPI fragments.

// `Config::public_view` is one large `json!` literal.
#![recursion_limit = "256"]

pub mod a2a;
pub mod admin;
pub mod ai;
pub mod assist;
pub mod audit;
pub mod auth_apikey;
pub mod auth_basic;
pub mod auth_hmac;
pub mod auth_jwt;
pub mod auth_mtls;
pub mod catalog;
pub mod cert_state;
pub mod checkpoints;
pub mod cli;
pub mod collections;
pub mod compression;
pub mod config;
pub mod configdoc;
pub mod content_negotiation;
pub mod control;
pub mod control_auth;
pub mod control_oauth;
pub mod cookies;
pub mod diagnostics;
pub mod echo;
pub mod egress;
pub mod events;
pub mod fault;
pub mod flaky;
pub mod graphql;
pub mod grpc;
pub mod guardrails;
pub mod harness;
pub mod health;
pub mod identity;
pub mod image;
pub mod info;
pub mod inspector;
pub mod jsonrpc;
pub mod jwt_state;
pub mod keys;
pub mod landing;
pub mod limits;
pub mod logging;
pub mod login;
pub mod mcp;
pub mod metrics;
pub mod mocks;
pub mod oidc;
pub mod openapi;
pub mod orchestration;
pub mod packs;
pub mod page;
pub mod portal;
pub mod random;
pub mod rbac;
pub mod recordings;
pub mod redirects;
pub mod replay;
pub mod request_bin;
pub mod response_shaping;
pub mod scenarios;
pub mod secret_requests;
pub mod server;
pub mod session;
pub mod settings;
pub mod soap;
pub mod sourcecontrol;
pub mod sse;
pub mod sso;
pub mod state;
pub mod status;
pub mod storyboards;
pub mod transfer;
pub mod types;
pub mod ui;
pub mod webhooks;
pub mod websocket;

#[cfg(test)]
pub mod test_support;

use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderName, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{middleware, Json, Router};
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer, ExposeHeaders};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::{DefaultOnFailure, DefaultOnResponse, TraceLayer};
use tower_http::LatencyUnit;

pub use config::Config;
pub use server::{run, start, start_with_state, Error, RunningServer};
pub use state::AppState;

/// Every module's router. Register new modules here (once), plus in
/// `catalog::all()` and (for OpenAPI) in `openapi.rs`.
pub const ROUTERS: &[fn(&AppState) -> Router<AppState>] = &[
    landing::router,
    health::router,
    echo::router,
    status::router,
    response_shaping::router,
    redirects::router,
    cookies::router,
    info::router,
    random::router,
    image::router,
    auth_basic::router,
    auth_apikey::router,
    auth_hmac::router,
    auth_jwt::router,
    oidc::router,
    auth_mtls::router,
    mcp::router,
    mcp::manage::router,
    mcp::manage::agents::api::router,
    configdoc::api::router,
    sourcecontrol::api::router,
    mcp::inspector::router,
    mcp::registry::router,
    portal::router,
    ai::router,
    a2a::router,
    graphql::router,
    orchestration::router,
    soap::router,
    websocket::router,
    identity::router,
    flaky::router,
    request_bin::router,
    mocks::router,
    sse::router,
    webhooks::router,
    guardrails::router,
    compression::router,
    transfer::router,
    jsonrpc::router,
    collections::router,
    openapi::router,
    inspector::router,
    control::router,
    control_oauth::router,
    login::router,
    rbac::api::router,
    rbac::project_api::router,
    sso::api::router,
    audit::router,
    assist::router,
    settings::router,
    diagnostics::router,
    scenarios::router,
    recordings::router,
    replay::router,
    storyboards::router,
    packs::router,
    events::router,
    checkpoints::router,
    egress::router,
    harness::router,
    metrics::router,
    limits::router,
    keys::router,
    ui::router,
    secret_requests::router,
];

/// Build the complete application: all module routers plus the middleware
/// stack (outermost first): request id, tracing, metrics, request id
/// propagation, CORS, control-plane auth, API keys, plan limits,
/// time-to-headers timeout, harness correlation, inspector capture, body
/// limit, fault injection.
pub fn build_app(state: AppState) -> Router {
    let config = state.config.clone();

    let mut router = Router::new();
    for make in ROUTERS {
        router = router.merge(make(&state));
    }

    // The one permission check of the control plane: a route layer, so it
    // sees the matched route template and runs before any handler (and its
    // body extractors). Authentication happened outside (control auth, or
    // the key layer in shared mode).
    let router = router.route_layer(middleware::from_fn_with_state(
        state.clone(),
        control_auth::check_route,
    ));
    // The audit log (outside the check, so it records the refusals too):
    // every mutating control route, every refusal naming a permission, and
    // the sign-ins handlers name.
    let router = router.route_layer(middleware::from_fn_with_state(state.clone(), audit::layer));

    let mut router = router
        .fallback(not_found)
        // innermost: per-route fault injection
        .layer(middleware::from_fn_with_state(
            config.clone(),
            fault::inject,
        ))
        .layer(DefaultBodyLimit::max(config.body_limit))
        .layer(RequestBodyLimitLayer::new(config.body_limit))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            inspector::capture,
        ));

    // Harness correlation (RUSTYBIN_HARNESS): verifies the marker of a
    // harness request, records what arrived, decides whether the inspector
    // captures it, and tags the answer. One header lookup otherwise.
    if state.harness.is_some() {
        router = router.layer(middleware::from_fn_with_state(
            state.clone(),
            harness::correlate::layer,
        ));
    }

    // Time-to-headers timeout: tower-http's TimeoutLayer bounds the time until
    // the response future resolves, never the streaming body, so SSE and
    // WebSocket connections are not cut off.
    if config.request_timeout_secs > 0 {
        router = router.layer(TimeoutLayer::with_status_code(
            StatusCode::SERVICE_UNAVAILABLE,
            Duration::from_secs(config.request_timeout_secs),
        ));
    }

    // Plan limits: before inspector capture and fault injection so a
    // rejected request costs almost nothing. A no-op with plan `none`
    // (in shared mode each API key brings its own limits).
    if config.limits.active() || state.keys.shared() {
        router = router.layer(middleware::from_fn_with_state(
            state.clone(),
            limits::enforce,
        ));
    }

    // API keys (RUSTYBIN_SHARED_MODE, RUSTYBIN_REQUIRE_KEY): outside plan
    // limits, which apply the key's limits. In shared mode this layer also
    // authenticates the control plane (admin token, the key itself, or a
    // control JWT bound to a key).
    if state.keys.enabled() {
        router = router.layer(middleware::from_fn_with_state(state.clone(), keys::enforce));
    }

    // Control-plane auth (RUSTYBIN_CONTROL_AUTH): before plan limits so an
    // unauthenticated control request costs nothing; inside CORS so
    // preflights are answered and 401s carry CORS headers. Shared mode
    // authenticates the control plane in the key layer instead.
    if config.control_auth != control_auth::ControlAuth::Open && !state.keys.shared() {
        router = router.layer(middleware::from_fn_with_state(
            state.clone(),
            control_auth::enforce,
        ));
    }

    let cors = cors_layer(
        &config.cors_allow_origins,
        config.limits.active() || state.keys.shared(),
    );
    let own_cors = scenarios::OwnCors {
        state: state.clone(),
        hold: cors.is_some(),
    };
    if let Some(cors) = cors {
        // The mock of a gateway scenario's `cors` run gets no CORS from
        // this instance, so the gateway's is what a check sees:
        // `scenarios::own_cors` (outside both CORS layers) holds its
        // `OPTIONS` requests past them, `restore_preflight` puts them back.
        router = router.layer(middleware::from_fn(scenarios::restore_preflight));
        router = router.layer(cors);
        // The control plane answers cross-origin only to the origins
        // RUSTYBIN_CORS_ORIGINS names (never to `*`): a web page the
        // operator opens must not sign in with the default password or
        // drive an open control plane from the browser.
        router = router.layer(middleware::from_fn_with_state(
            std::sync::Arc::new(listed_origins(&config.cors_allow_origins)),
            control_cors,
        ));
    }
    // A `cors` run's mock answers CORS only as its last check asked.
    router = router.layer(middleware::from_fn_with_state(
        own_cors,
        scenarios::own_cors,
    ));

    // A client-only harness node with RUSTYBIN_HARNESS_DATA_PLANE=off serves
    // only the liveness root, the control plane, the console and the
    // verification token: a smaller surface on a load generator.
    if config.harness.enabled
        && !config.harness.data_plane
        && config.harness.is_client()
        && !config.harness.is_server()
    {
        router = router.layer(middleware::from_fn(harness::api::data_plane_off));
    }

    let router = router
        .layer(PropagateRequestIdLayer::x_request_id())
        // Metrics: sees every response (CORS preflights, 401s, 429s, timeouts)
        // and the matched route template.
        .layer(middleware::from_fn_with_state(
            state.metrics.clone(),
            metrics::track,
        ))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|req: &axum::http::Request<axum::body::Body>| {
                    let request_id = req
                        .headers()
                        .get("x-request-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("-");
                    tracing::info_span!(
                        "request",
                        method = %req.method(),
                        path = %req.uri().path(),
                        request_id = %request_id,
                    )
                })
                .on_request(())
                .on_response(
                    DefaultOnResponse::new()
                        .level(tracing::Level::INFO)
                        .latency_unit(LatencyUnit::Millis),
                )
                // 5xx responses are normal for a stub service (/status/503,
                // /flaky, fault injection): do not log them as errors.
                .on_failure(
                    DefaultOnFailure::new()
                        .level(tracing::Level::DEBUG)
                        .latency_unit(LatencyUnit::Millis),
                ),
        )
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .with_state(state.clone());

    // Host-based mock URLs rewrite the path before routing, so they wrap the
    // finished router.
    let router = if config.mocks_host.is_some()
        || (config.self_service.enabled && config.self_service.host.is_some())
    {
        Router::new()
            .fallback_service(router)
            .layer(middleware::from_fn_with_state(config, mocks::host::route))
    } else {
        router
    };
    // In-process requests (the management MCP's try_request) go through the
    // same stack. A state built into several apps keeps the first.
    let _ = state.router.set(router.clone());
    router
}

/// CORS for browser clients (the UI, docs, demos). `None` disables the layer
/// (`RUSTYBIN_CORS_ORIGINS=off`) so a gateway's own CORS handling can be shown.
/// Every `OPTIONS` is answered here as a preflight (tower-http's `CorsLayer`
/// does not look for `Access-Control-Request-Method`); the mock of a gateway
/// scenario's `cors` run is the exception (`scenarios::own_cors`).
fn cors_layer(origins: &[String], plan_headers: bool) -> Option<CorsLayer> {
    if origins.is_empty() {
        return None;
    }
    let mut expose = vec![
        HeaderName::from_static("x-request-id"),
        HeaderName::from_static("x-rustybin-fault"),
        header::CONTENT_LENGTH,
        // Mock LLM metadata, readable by browser clients (the console's
        // AI playground when it sends through a gateway).
        HeaderName::from_static("x-rustybin-request-id"),
        HeaderName::from_static("x-rustybin-credential"),
        HeaderName::from_static("x-rustybin-provider"),
        HeaderName::from_static("x-rustybin-model"),
        HeaderName::from_static("x-rustybin-mode"),
        // MCP clients in browsers need these (session, version, OAuth challenge).
        HeaderName::from_static("mcp-session-id"),
        HeaderName::from_static("mcp-protocol-version"),
        header::WWW_AUTHENTICATE,
        // OpenAPI mocks: which mock and operation answered, and how.
        HeaderName::from_static("x-rustybin-mock"),
        HeaderName::from_static("x-rustybin-mock-operation"),
        HeaderName::from_static("x-rustybin-mock-source"),
        HeaderName::from_static("x-rustybin-mock-validation"),
        header::ALLOW,
    ];
    if plan_headers {
        expose.extend([
            header::RETRY_AFTER,
            HeaderName::from_static("ratelimit"),
            HeaderName::from_static("ratelimit-policy"),
            HeaderName::from_static(limits::LIMIT_HEADER),
            HeaderName::from_static(limits::PLAN_HEADER),
            HeaderName::from_static(limits::QUOTA_REMAINING_HEADER),
        ]);
    }
    let allow_origin = if origins.iter().any(|o| o == "*") {
        AllowOrigin::any()
    } else {
        let list: Vec<_> = origins.iter().filter_map(|o| o.parse().ok()).collect();
        AllowOrigin::list(list)
    };
    Some(
        CorsLayer::new()
            .allow_origin(allow_origin)
            .allow_methods(AllowMethods::mirror_request())
            .allow_headers(AllowHeaders::mirror_request())
            .expose_headers(ExposeHeaders::list(expose))
            .max_age(Duration::from_secs(600)),
    )
}

/// The origins named explicitly in `RUSTYBIN_CORS_ORIGINS` (not `*`),
/// without a trailing slash.
fn listed_origins(origins: &[String]) -> Vec<String> {
    origins
        .iter()
        .map(|o| o.trim().trim_end_matches('/').to_string())
        .filter(|o| !o.is_empty() && o != "*")
        .collect()
}

/// Paths that answer cross-origin only to listed origins: the control plane
/// (`/_rustybin/*`, the sign-in and the OAuth endpoints included). The OAuth
/// discovery documents under `/.well-known/` stay on the data plane's policy.
pub fn is_cross_origin_closed(path: &str) -> bool {
    path == "/_rustybin" || path.starts_with("/_rustybin/")
}

/// Drop the CORS answer of a control-plane request whose `Origin` is not
/// listed: a browser then refuses the preflight and hides the response from
/// the page. Same-origin requests need no CORS headers.
async fn control_cors(
    axum::extract::State(listed): axum::extract::State<std::sync::Arc<Vec<String>>>,
    req: axum::extract::Request,
    next: middleware::Next,
) -> Response {
    if !is_cross_origin_closed(req.uri().path()) {
        return next.run(req).await;
    }
    let allowed = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .is_some_and(|o| {
            let o = o.trim().trim_end_matches('/');
            listed.iter().any(|l| l.eq_ignore_ascii_case(o))
        });
    let mut resp = next.run(req).await;
    if !allowed {
        let names: Vec<HeaderName> = resp
            .headers()
            .keys()
            .filter(|k| k.as_str().starts_with("access-control-"))
            .cloned()
            .collect();
        for name in names {
            resp.headers_mut().remove(name);
        }
    }
    resp
}

async fn not_found(method: Method, uri: Uri) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": "not found",
            "method": method.as_str(),
            "path": uri.path(),
            "hint": "GET / lists every endpoint; /openapi.json has the full spec",
        })),
    )
        .into_response()
}
