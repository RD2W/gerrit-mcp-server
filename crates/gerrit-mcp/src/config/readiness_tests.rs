// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests for `transport.ready_timeout_secs` and its environment override.
//!
//! Environment access is serialized through the crate-wide test helper.

use super::test_support::with_env;
use super::*;

#[test]
fn default_ready_timeout_is_five_seconds() {
    assert_eq!(Config::default().transport.ready_timeout_secs, 5);
}

#[test]
fn ready_timeout_env_override() {
    with_env("MCP_READY_TIMEOUT_SECS", "7", || {
        let mut config = Config::default();
        config.apply_env_overrides();
        assert_eq!(config.transport.ready_timeout_secs, 7);
    });
}

#[test]
fn invalid_ready_timeout_env_keeps_default() {
    with_env("MCP_READY_TIMEOUT_SECS", "not-a-number", || {
        let mut config = Config::default();
        config.apply_env_overrides();
        assert_eq!(config.transport.ready_timeout_secs, 5);
    });
}

#[test]
fn zero_ready_timeout_fails_validation() {
    let mut config = Config::default();
    config.transport.ready_timeout_secs = 0;
    assert!(config.validate().is_err());
}

#[test]
fn zero_ready_timeout_env_is_rejected_by_validation() {
    with_env("MCP_READY_TIMEOUT_SECS", "0", || {
        let mut config = Config::default();
        config.apply_env_overrides();
        assert!(config.validate().is_err());
    });
}
