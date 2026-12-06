// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Shared environment-isolation helpers for config tests.
//!
//! `apply_env_overrides` reads process-global variables, so every test that
//! mutates the environment must serialize on [`ENV_LOCK`] — including tests in
//! different modules of this crate.

use std::cell::Cell;
use std::sync::Mutex;

/// Serializes access to process environment variables between tests.
pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// True while this thread holds `ENV_LOCK` — makes nested `with_env`
    /// calls (e.g. `mcp_log_level_wins_over_rust_log`) re-entrant instead of
    /// deadlocking on the non-reentrant mutex.
    pub(crate) static ENV_LOCK_HELD: Cell<bool> = const { Cell::new(false) };
}

/// Sets an env var for the duration of the closure and restores the
/// environment afterwards.
pub(crate) fn with_env<R>(k: &str, v: &str, f: impl FnOnce() -> R) -> R {
    let nested = ENV_LOCK_HELD.with(Cell::get);
    // The guard must outlive the closure — declaring it inside the `if`
    // would drop the lock immediately and un-serialize this section.
    let _guard = if nested {
        None
    } else {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ENV_LOCK_HELD.set(true);
        Some(guard)
    };
    // SAFETY: serialized by ENV_LOCK (or already held by this thread)
    unsafe { std::env::set_var(k, v) };
    let result = f();
    // SAFETY: cleanup, serialized by ENV_LOCK
    unsafe { std::env::remove_var(k) };
    if !nested {
        ENV_LOCK_HELD.set(false);
    }
    result
}
