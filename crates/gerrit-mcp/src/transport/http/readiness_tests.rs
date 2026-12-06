// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests for the `/readyz` route wiring in [`build_app`].

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use gerrit_core::domain::{MockGerritRepository, QueryProbe, Readiness};
use tower::ServiceExt;

use super::*;

fn app_with(readiness: Readiness) -> Router {
    let mock = MockGerritRepository::default();
    mock.push_readiness_result(readiness);
    let ready_state = ReadyState {
        repo: Arc::new(mock),
        timeout: Duration::from_secs(1),
    };
    build_app(
        Router::new(),
        "/healthz",
        "/readyz",
        "/metrics",
        "",
        ready_state,
    )
}

async fn get(app: Router, uri: &str) -> StatusCode {
    app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

fn healthy() -> Readiness {
    Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Ok,
    }
}

#[tokio::test]
async fn readyz_route_returns_200_when_ready() {
    assert_eq!(get(app_with(healthy()), "/readyz").await, StatusCode::OK);
}

#[tokio::test]
async fn readyz_route_returns_503_when_unreachable() {
    assert_eq!(
        get(app_with(Readiness::unreachable()), "/readyz").await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn readyz_route_returns_200_degraded_when_query_forbidden() {
    let readiness = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Forbidden,
    };
    assert_eq!(get(app_with(readiness), "/readyz").await, StatusCode::OK);
}

#[tokio::test]
async fn healthz_route_stays_ok() {
    assert_eq!(get(app_with(healthy()), "/healthz").await, StatusCode::OK);
}
