// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests that the service layer forwards the readiness probe untouched.

use std::time::Duration;

use super::*;

#[tokio::test]
async fn readiness_forwards_to_inner_repository() {
    let mock = MockGerritRepository::default();
    let expected = Readiness {
        reachable: true,
        version: Some("3.9.6".to_string()),
        query: QueryProbe::Ok,
    };
    mock.push_readiness_result(expected.clone());

    let service = GerritService::new(mock)
        .with_cache(Duration::from_secs(30), 10)
        .with_rate_limit(1, 1);

    let result = service.readiness(Duration::from_secs(1)).await;

    assert_eq!(result, expected);
}
