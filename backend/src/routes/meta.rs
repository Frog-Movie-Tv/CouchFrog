use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

use crate::state::AppState;

/// Liveness for the container healthcheck and for the deploy script, which
/// rolls back when this does not come back 200. Deliberately outside `/api`
/// and outside the auth wall: a load balancer cannot sign in, and it tells
/// an unauthenticated caller nothing but the version.
pub async fn healthz(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let db_ok = crate::db::is_up(&state.pool).await;
    let code = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        code,
        Json(json!({
            "ok": db_ok,
            "version": env!("CARGO_PKG_VERSION"),
        })),
    )
}

/// Ready to serve: the database answers and so does TMDB, with this
/// instance's own key, which every page of titles needs. For an outside
/// monitor; the status page reads `/status.json`. TMDB is asked at most once
/// a minute however often it is polled.
pub async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    let db_ok = crate::db::is_up(&state.pool).await;
    let tmdb = if !state.tmdb.is_configured() {
        None
    } else {
        let kept = *LAST.lock().unwrap_or_else(|e| e.into_inner());
        Some(match kept {
            Some((at, ok)) if at.elapsed() < Duration::from_secs(60) => ok,
            _ => {
                let asked = tokio::time::timeout(
                    Duration::from_secs(3),
                    state.tmdb.fetch("/configuration", &[]),
                )
                .await;
                let ok = matches!(asked, Ok(Ok(_)));
                *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), ok));
                ok
            }
        })
    };
    let ready = db_ok && tmdb != Some(false);
    let code = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        code,
        Json(json!({
            "ready": ready,
            "database": db_ok,
            // Null when this instance has no TMDB key: nothing to reach.
            "tmdb": tmdb,
            "version": env!("CARGO_PKG_VERSION"),
        })),
    )
}

/// Frog itself, the services it reads from, and Oracle Cloud, for the status
/// page. Only reads what the worker found (`crate::uptime`).
pub async fn status(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let db_ok = crate::db::is_up(&state.pool).await;
    (
        StatusCode::OK,
        Json(json!({
            "frog": {
                "ok": db_ok,
                "version": env!("CARGO_PKG_VERSION"),
            },
            "services": state.uptime.services(),
            "oracle": state.uptime.oracle(),
            "every_seconds": crate::uptime::EVERY.as_secs(),
            "at": crate::clock::now(),
        })),
    )
}

pub async fn health(State(state): State<AppState>) -> Json<Value> {
    let db_ok = crate::db::is_up(&state.pool).await;

    Json(json!({
        "ok": db_ok,
        "version": env!("CARGO_PKG_VERSION"),
        "tmdb_configured": state.tmdb.is_configured(),
        "region": state.config.region,
        // The instance's own addresses; any may be missing, and the app hides
        // whatever points at one that is.
        "links": crate::brand::links(),
    }))
}
