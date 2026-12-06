// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maxim Krutovercev (RD2W) <mkrutovercev@yandex.ru>

//! Health check, readiness probe, and Prometheus metrics endpoints.
//!
//! - `/healthz` — liveness: always returns 200 if the process is alive.
//! - `/readyz`  — readiness: 200 `ready`/`degraded`, 503 `not_ready` — a
//!   budget-bounded live probe of the Gerrit backend.
//! - `/metrics` — Prometheus exposition format.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use gerrit_core::domain::{GerritRepository, QueryProbe, Readiness};
use serde_json::json;

// ---------------------------------------------------------------------------
// Metrics counters
// ---------------------------------------------------------------------------

/// Global metrics singleton (created once on first access).
#[derive(Debug)]
pub struct Metrics {
    /// Total MCP tool calls processed.
    tool_calls_total: AtomicU64,
    /// Tool calls that returned an error.
    tool_calls_errors: AtomicU64,
    /// Total queries processed (subset of tool_calls).
    queries_total: AtomicU64,
    /// Process start time (for uptime).
    started_at: Instant,
}

static METRICS: OnceLock<Metrics> = OnceLock::new();

#[must_use]
pub fn metrics() -> &'static Metrics {
    METRICS.get_or_init(Metrics::new)
}

impl Metrics {
    fn new() -> Self {
        Self {
            tool_calls_total: AtomicU64::new(0),
            tool_calls_errors: AtomicU64::new(0),
            queries_total: AtomicU64::new(0),
            started_at: Instant::now(),
        }
    }

    pub fn record_tool_call(&self) {
        self.tool_calls_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_tool_error(&self) {
        self.tool_calls_errors.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_query(&self) {
        self.queries_total.fetch_add(1, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Axum handlers
// ---------------------------------------------------------------------------

/// State shared by the readiness handler.
pub struct ReadyState<R: GerritRepository> {
    /// Repository used for the probe.
    pub repo: Arc<R>,
    /// Upper bound for one readiness probe.
    pub timeout: Duration,
}

impl<R: GerritRepository> Clone for ReadyState<R> {
    fn clone(&self) -> Self {
        Self {
            repo: Arc::clone(&self.repo),
            timeout: self.timeout,
        }
    }
}

/// Liveness handler — always 200 if the process is running.
pub async fn health_handler() -> Json<serde_json::Value> {
    Json(json!({"status": "ok"}))
}

/// Readiness handler — probes Gerrit and reports `ready`, `degraded` or
/// `not_ready`.
pub async fn ready_handler<R>(
    State(state): State<ReadyState<R>>,
) -> (StatusCode, Json<serde_json::Value>)
where
    R: GerritRepository + Send + Sync + 'static,
{
    // Defense in depth: the trait contract says implementations are
    // budget-bounded, but an implementation that ignores the budget must not
    // hang the handler. Give the probe up to twice its budget, then report
    // not_ready.
    let readiness = match tokio::time::timeout(
        state.timeout.saturating_mul(2),
        state.repo.readiness(state.timeout),
    )
    .await
    {
        Ok(readiness) => readiness,
        Err(_) => {
            tracing::warn!(
                timeout_secs = state.timeout.as_secs_f64(),
                "readiness: probe exceeded its budget"
            );
            Readiness::unreachable()
        }
    };

    let (status, status_str) = if !readiness.reachable {
        (StatusCode::SERVICE_UNAVAILABLE, "not_ready")
    } else {
        match readiness.query {
            QueryProbe::Ok => (StatusCode::OK, "ready"),
            QueryProbe::Forbidden => (StatusCode::OK, "degraded"),
            QueryProbe::Failed | QueryProbe::Skipped => {
                (StatusCode::SERVICE_UNAVAILABLE, "not_ready")
            }
        }
    };

    let query_str = match readiness.query {
        QueryProbe::Ok => "ok",
        QueryProbe::Forbidden => "forbidden",
        QueryProbe::Failed => "failed",
        QueryProbe::Skipped => "skipped",
    };

    (
        status,
        Json(json!({
            "status": status_str,
            "gerrit": {
                "reachable": readiness.reachable,
                "version": readiness.version,
                "query": query_str,
            }
        })),
    )
}

/// Prometheus metrics exposition handler.
pub async fn metrics_handler() -> String {
    let m = metrics();
    let uptime = m.started_at.elapsed().as_secs();
    let tool_calls = m.tool_calls_total.load(Ordering::Relaxed);
    let errors = m.tool_calls_errors.load(Ordering::Relaxed);
    let queries = m.queries_total.load(Ordering::Relaxed);

    format!(
        "# HELP gerrit_mcp_up Whether the server is up (1=alive)\n\
         # TYPE gerrit_mcp_up gauge\n\
         gerrit_mcp_up 1\n\
         # HELP gerrit_mcp_uptime_seconds Server uptime in seconds\n\
         # TYPE gerrit_mcp_uptime_seconds counter\n\
         gerrit_mcp_uptime_seconds {uptime}\n\
         # HELP gerrit_mcp_tool_calls_total Total MCP tool calls\n\
         # TYPE gerrit_mcp_tool_calls_total counter\n\
         gerrit_mcp_tool_calls_total {tool_calls}\n\
         # HELP gerrit_mcp_tool_errors_total Tool calls that returned errors\n\
         # TYPE gerrit_mcp_tool_errors_total counter\n\
         gerrit_mcp_tool_errors_total {errors}\n\
         # HELP gerrit_mcp_queries_total Queries processed\n\
         # TYPE gerrit_mcp_queries_total counter\n\
         gerrit_mcp_queries_total {queries}\n"
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_returns_ok() {
        let resp = health_handler().await;
        assert_eq!(resp["status"], "ok");
    }

    #[tokio::test]
    async fn metrics_includes_counters() {
        metrics().record_tool_call();
        metrics().record_query();
        metrics().record_tool_error();

        let out = metrics_handler().await;
        assert!(out.contains("gerrit_mcp_up 1"));
        assert!(out.contains("gerrit_mcp_tool_calls_total"));
        assert!(out.contains("gerrit_mcp_queries_total"));
        assert!(out.contains("gerrit_mcp_tool_errors_total"));
        assert!(out.contains("gerrit_mcp_uptime_seconds"));
    }

    #[test]
    fn metrics_singleton() {
        let m1 = metrics();
        let m2 = metrics();
        assert!(std::ptr::eq(m1, m2));
    }
}

#[cfg(test)]
mod readiness_tests;
