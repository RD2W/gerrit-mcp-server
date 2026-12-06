// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Tests for `transport.ready_timeout_secs` and its environment override.
//!
//! The environment is process-global, so the tests that mutate it serialize on
//! a local lock (the workspace test run is also invoked with
//! `--test-threads=1`).

use std::cell::Cell;
use std::sync::Mutex;

use super::*;

static ENV_LOCK: Mutex<()> = Mutex::new(());
thread_local! {
    static ENV_LOCK_HELD: Cell<bool> = const { Cell::new(false) };
}

fn with_env<R>(key: &str, value: &str, f: impl FnOnce() -> R) -> R {
    let nested = ENV_LOCK_HELD.with(Cell::get);
    let _guard = if nested {
        None
    } else {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ENV_LOCK_HELD.set(true);
        Some(guard)
    };
    // SAFETY: serialized by ENV_LOCK (or already held by this thread).
    unsafe { std::env::set_var(key, value) };
    let result = f();
    // SAFETY: cleanup, serialized by ENV_LOCK.
    unsafe { std::env::remove_var(key) };
    if !nested {
        ENV_LOCK_HELD.set(false);
    }
    result
}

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
