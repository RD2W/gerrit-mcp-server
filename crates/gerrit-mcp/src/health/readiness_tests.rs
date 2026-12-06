// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests for the `/readyz` handler's status and payload mapping.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use gerrit_core::domain::{MockGerritRepository, QueryProbe, Readiness};

use super::*;

fn state_with(readiness: Readiness) -> ReadyState<MockGerritRepository> {
    let mock = MockGerritRepository::default();
    mock.push_readiness_result(readiness);
    ReadyState {
        repo: Arc::new(mock),
        timeout: Duration::from_secs(1),
    }
}

fn healthy() -> Readiness {
    Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Ok,
    }
}

#[tokio::test]
async fn ok_query_maps_to_200_ready() {
    let (status, body) = ready_handler(State(state_with(healthy()))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.0["status"], "ready");
    assert_eq!(body.0["gerrit"]["reachable"], true);
    assert_eq!(body.0["gerrit"]["version"], "3.9.6");
    assert_eq!(body.0["gerrit"]["query"], "ok");
}

#[tokio::test]
async fn unreachable_backend_maps_to_503_not_ready() {
    let (status, body) = ready_handler(State(state_with(Readiness::unreachable()))).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body.0["status"], "not_ready");
    assert_eq!(body.0["gerrit"]["reachable"], false);
    assert!(body.0["gerrit"]["version"].is_null());
    assert_eq!(body.0["gerrit"]["query"], "skipped");
}

#[tokio::test]
async fn failed_query_maps_to_503_not_ready() {
    let readiness = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Failed,
    };
    let (status, body) = ready_handler(State(state_with(readiness))).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body.0["status"], "not_ready");
    assert_eq!(body.0["gerrit"]["query"], "failed");
}

#[tokio::test]
async fn forbidden_query_maps_to_200_degraded() {
    let readiness = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Forbidden,
    };
    let (status, body) = ready_handler(State(state_with(readiness))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.0["status"], "degraded");
    assert_eq!(body.0["gerrit"]["query"], "forbidden");
}

#[tokio::test]
async fn skipped_query_while_reachable_maps_to_503() {
    let readiness = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Skipped,
    };
    let (status, body) = ready_handler(State(state_with(readiness))).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body.0["status"], "not_ready");
    assert_eq!(body.0["gerrit"]["query"], "skipped");
}

#[tokio::test]
async fn hung_probe_is_bounded_by_handler_timeout() {
    let mock = MockGerritRepository::default();
    mock.push_readiness_result(healthy());
    mock.set_readiness_delay(Some(Duration::from_millis(300)));
    let state = ReadyState {
        repo: Arc::new(mock),
        timeout: Duration::from_millis(50),
    };

    let (status, body) = ready_handler(State(state)).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body.0["status"], "not_ready");
}
