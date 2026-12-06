// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Wiremock tests for the readiness probe composition in [`GerritClient`].
//!
//! Covers the backend classification: version failure, change-query success,
//! backend failure (5xx), authorization failure (403) and a query that exceeds
//! the probe budget.

use std::time::Duration;

use reqwest::Client;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const XSSI_JSON: &str = ")]}'\n";

fn test_client(base_url: &str) -> GerritClient {
    let tls_config = tls::build_tls_connector(&TlsConfig {
        verify_ssl: false,
        ..Default::default()
    })
    .unwrap();
    let http = Client::builder()
        .timeout(Duration::from_secs(5))
        .use_preconfigured_tls(tls_config)
        .build()
        .unwrap();
    GerritClient {
        client: http,
        base_url: base_url.to_string(),
        auth: AuthMode::Bearer("test-token".into()),
    }
}

async fn mount_version(server: &MockServer, status: u16) {
    let template = if status == 200 {
        ResponseTemplate::new(200).set_body_string(format!("{XSSI_JSON}\"3.9.6\""))
    } else {
        ResponseTemplate::new(status)
    };
    Mock::given(method("GET"))
        .and(path("/a/config/server/version"))
        .respond_with(template)
        .mount(server)
        .await;
}

async fn mount_changes(server: &MockServer, template: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/a/changes/"))
        .respond_with(template)
        .mount(server)
        .await;
}

#[tokio::test]
async fn healthy_backend_reports_version_and_ok_query() {
    let server = MockServer::start().await;
    mount_version(&server, 200).await;
    mount_changes(
        &server,
        ResponseTemplate::new(200).set_body_string(format!("{XSSI_JSON}[]")),
    )
    .await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_secs(5)).await;

    assert_eq!(
        readiness,
        Readiness {
            reachable: true,
            version: Some("3.9.6".to_string()),
            query: QueryProbe::Ok,
        }
    );
}

#[tokio::test]
async fn version_failure_marks_backend_unreachable() {
    let server = MockServer::start().await;
    mount_version(&server, 500).await;
    // The query probe must not run once the version probe has failed.
    Mock::given(method("GET"))
        .and(path("/a/changes/"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_secs(5)).await;

    assert_eq!(readiness, Readiness::unreachable());
    server.verify().await;
}

#[tokio::test]
async fn version_timeout_marks_backend_unreachable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a/config/server/version"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(300))
                .set_body_string(format!("{XSSI_JSON}\"3.9.6\"")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/a/changes/"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_millis(80)).await;

    assert_eq!(readiness, Readiness::unreachable());
    server.verify().await;
}

#[tokio::test]
async fn query_server_error_is_a_failed_probe() {
    let server = MockServer::start().await;
    mount_version(&server, 200).await;
    mount_changes(&server, ResponseTemplate::new(500)).await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_secs(5)).await;

    assert!(readiness.reachable);
    assert_eq!(readiness.version.as_deref(), Some("3.9.6"));
    assert_eq!(readiness.query, QueryProbe::Failed);
}

#[tokio::test]
async fn query_unauthorized_is_reported_as_forbidden() {
    let server = MockServer::start().await;
    mount_version(&server, 200).await;
    mount_changes(&server, ResponseTemplate::new(401)).await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_secs(5)).await;

    assert!(readiness.reachable);
    assert_eq!(readiness.query, QueryProbe::Forbidden);
}

#[tokio::test]
async fn query_forbidden_is_reported_separately_from_failure() {
    let server = MockServer::start().await;
    mount_version(&server, 200).await;
    mount_changes(&server, ResponseTemplate::new(403)).await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_secs(5)).await;

    assert!(readiness.reachable);
    assert_eq!(readiness.version.as_deref(), Some("3.9.6"));
    assert_eq!(readiness.query, QueryProbe::Forbidden);
}

#[tokio::test]
async fn query_exceeding_budget_is_a_failed_probe() {
    let server = MockServer::start().await;
    mount_version(&server, 200).await;
    mount_changes(
        &server,
        ResponseTemplate::new(200)
            .set_delay(Duration::from_millis(300))
            .set_body_string(format!("{XSSI_JSON}[]")),
    )
    .await;

    let client = test_client(&format!("{}/a", server.uri()));
    let readiness = client.readiness(Duration::from_millis(80)).await;

    assert!(readiness.reachable);
    assert_eq!(readiness.query, QueryProbe::Failed);
}
