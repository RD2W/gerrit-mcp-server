// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests for the `/readyz` route wiring in [`build_app`].

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use gerrit_core::domain::{MockGerritRepository, QueryProbe, Readiness};
use gerrit_core::infrastructure::auth::AuthMode;
use gerrit_core::infrastructure::client::{GerritClient, GerritClientConfig};
use gerrit_core::infrastructure::tls::TlsConfig;
use tower::ServiceExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const XSSI_JSON: &str = ")]}'\n";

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

async fn get(app: Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let response = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, value)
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
    let (status, body) = get(app_with(healthy()), "/readyz").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
    assert_eq!(body["gerrit"]["query"], "ok");
}

#[tokio::test]
async fn readyz_route_returns_503_when_unreachable() {
    let (status, body) = get(app_with(Readiness::unreachable()), "/readyz").await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["status"], "not_ready");
    assert_eq!(body["gerrit"]["query"], "skipped");
}

#[tokio::test]
async fn readyz_route_returns_200_degraded_when_query_forbidden() {
    let readiness = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Forbidden,
    };
    let (status, body) = get(app_with(readiness), "/readyz").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "degraded");
    assert_eq!(body["gerrit"]["query"], "forbidden");
}

#[tokio::test]
async fn healthz_route_stays_ok() {
    let (status, body) = get(app_with(healthy()), "/healthz").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

/// End-to-end: a real [`GerritClient`] behind the route, no mock repository.
#[tokio::test]
async fn readyz_route_end_to_end_with_wiremock_backend() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a/config/server/version"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{XSSI_JSON}\"3.9.6\"")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/a/changes/"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{XSSI_JSON}[]")))
        .mount(&server)
        .await;

    let client = GerritClient::new(GerritClientConfig {
        base_url: format!("{}/a", server.uri()),
        auth: AuthMode::Bearer("test-token".into()),
        timeout: Duration::from_secs(5),
        tls: TlsConfig {
            verify_ssl: false,
            ..Default::default()
        },
        disable_url_normalization: true,
    })
    .unwrap();

    let ready_state = ReadyState {
        repo: Arc::new(client),
        timeout: Duration::from_secs(5),
    };
    let app = build_app(
        Router::new(),
        "/healthz",
        "/readyz",
        "/metrics",
        "",
        ready_state,
    );

    let (status, body) = get(app, "/readyz").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
    assert_eq!(body["gerrit"]["version"], "3.9.6");
    assert_eq!(body["gerrit"]["query"], "ok");
}
