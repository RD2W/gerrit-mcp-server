# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project aims to
follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Live `/readyz` readiness probe** — the endpoint now probes Gerrit
  (`GET /config/server/version`, then an open-changes query) instead of
  reporting a hardcoded status. It answers `200 ready`, `200 degraded`
  (Gerrit answers but denies the change query — a visibility/credentials
  issue, not an outage) or `503 not_ready` (unreachable, or the query failed),
  bypassing the result cache and the outbound rate limiter. The probe is
  bounded by the new `transport.ready_timeout_secs`
  (`MCP_READY_TIMEOUT_SECS`, default 5 s, HTTP transport only).
- **Invalid `MCP_READY_TIMEOUT_SECS`** values now log a warning and keep the
  previously loaded value instead of failing config loading; zero is rejected
  at startup.

## [1.5.0] — 2026-11-10

### Added

- **Configurable ticket extraction (`[bugs]`)** — `get_bugs_from_cl` and the
  `Bugs:` line of `get_change_details` now take their tracker definitions from
  the new `[bugs]` section (`[[bugs.trackers]]` with `name`, `footer_keys`,
  `footer_value` and optional `inline`), so supporting another bug tracker needs
  no code change. Without the section the built-in Bugzilla-style set
  (`Bug:`/`Fixes:`/`Closes:`, inline `b/123`) is used, so configs *without*
  `[bugs]` behave exactly as before. The config reference ships Bugzilla, Jira
  and Yandex Tracker examples. Output stays flat for a single tracker and
  becomes grouped by tracker name (`bugzilla: 12345; jira: PROJ-1234`) as soon
  as several match. Patterns are compiled with `regex-lite` and validated at
  startup: an invalid pattern aborts with the offending config path instead of
  silently extracting nothing, and the effective tracker set is logged at
  startup.

### Changed

- **Minimum supported Rust version raised to 1.99** — the project and the
  published Docker image are now built with Rust 1.99 (edition 2024).

- **Dependency refresh** — `rmcp` 3.5 → 3.9, `toml` 1.1.6 → 1.2.1,
  `tokio` 1.53.1 → 1.54.1, `lru` 0.18.5 → 0.19.0, plus patch-level bumps of
  `rustls`, `rustls-native-certs`, `schemars` and `serde_json`; no source
  changes were needed.

- **Rollout order for the `[bugs]` section** — `Config` is deserialised with
  `deny_unknown_fields`, so an image older than the release that introduces
  `[bugs]` fails at startup as soon as the config contains the section. Publish
  the new image **before** restarting a deployment with the new config; rolling
  the image back requires removing `[bugs]` from the config first. The default
  tracker set stays Bugzilla-only, so a Gerrit instance that uses Jira has to
  add its own `[[bugs.trackers]]` entry (see `config/config.example.toml`).

### Fixed

- **`get_change_details` could never print the `Bugs:` line** — Gerrit
  serialises `ChangeDetail` with `LOWER_CASE_WITH_UNDERSCORES`, but the model
  asked for `currentRevision`/`currentRevisionNumber`, so `current_revision`
  stayed `None` on a live Gerrit and the commit message was never found. Both
  fields now declare Gerrit's real wire keys, and a wire-level regression test
  feeds the real payload shape.
- **`list_change_files` reported `(+0, -0)` for every file** — `FileInfo` was
  read with camelCase keys (`linesInserted`, `linesDeleted`) while Gerrit sends
  `lines_inserted`/`lines_deleted`, and `#[serde(default)]` turned every miss
  into a silent zero. Modified files without a `status` also showed `[?]`
  instead of `[M]`, and the `C` status had no arm at all; both now map
  correctly.
- **`get_change_details` printed ~110 lines of zero-value votes** — with
  `DETAILED_LABELS` Gerrit returns an entry with `value: 0` for every account
  allowed to vote, and every such entry was printed as a vote. Only non-zero
  values are reported now, and the tool requests `DETAILED_ACCOUNTS` so voters
  render as `Jane Doe <jane@example.com>` instead of `by account <id>`.

## [1.4.1] — 2026-09-30

### Changed

- **`rmcp` 3.4.1 → 3.5.0** — lockfile-only bump; no source changes were needed
  (unlike 3.2.0 → 3.4.0, which required `ServerInfo` → `ServerConfig`).
- **Transitive dependency refresh** — 18 packages updated within their existing
  requirements: `hyper-util` 0.1.21, `tokio-rustls` 0.26.6,
  `rustls-platform-verifier` 0.7.1, `quinn-proto`/`quinn-udp`, `cc` 1.5.1,
  `smallvec` 1.16.2, `zerocopy` 0.8.59 and the wasm-only
  `js-sys`/`wasm-bindgen*`/`web-sys` set.
- **`lru` requirement tightened to `0.18`** — the previous `"0"` also allowed
  breaking 0.x minor bumps while the code targets the 0.18 API; no resolution
  change.
- **Docker base image `rust:1.98.0-alpine3.24` → `rust:1.98.1-alpine3.24`** —
  aligned with the toolchain used for local builds and CI. MSRV is unchanged at
  Rust 1.98.
- `matchit` stays at 0.8.4 (pinned by `axum 0.8.x`); the constraint is now
  documented in the workspace manifest.

### Removed

- **`rustls-pemfile`** — unmaintained (RUSTSEC-2025-0134, repository archived in
  August 2025). PEM parsing now uses `CertificateDer::pem_slice_iter()` from
  `rustls-pki-types`, which `rustls 0.23` already re-exports, so no new
  dependency was added and certificate loading behaves identically. A scan of
  the 27 direct dependencies against OSV reports **no advisories**.

### Fixed

- **`query_changes` sent `options` inside the `limit` value** — with both
  `limit` and `options` set the client built `…&n=2?o=LABELS`, so Gerrit
  answered `HTTP 400: "2?o=LABELS" is not a valid value for "-n"`; without a
  limit the options were swallowed by the `q=` value instead. Query strings are
  now assembled by a single helper that emits the `?`/`&` separators and
  percent-encodes values, so options reach Gerrit as their own `o=` parameters
  in `query_changes`, `query_changes_by_date_and_filters`, `get_change_details`,
  `changes_submitted_together` and `suggest_reviewers`.

## [1.4.0] — 2026-08-25

### Added

- **3 new core Gerrit API tools** — `get_revision_commit` (full commit object
  for a revision), `get_related_changes` (relation-chain panel with
  subject/status), `get_git_parent_changes` (changes that are parents of a
  change via the `parentof:` query). All pure core API; plugin tools remain
  out of scope.

### Changed

- **Minimum supported Rust version raised to 1.98** — the project and the
  published Docker image are now built with Rust 1.98 (edition 2024).

### Fixed

- **`add_reviewer` no longer bypasses server confirmation policy** — the tool
  no longer sends `confirmed: true` unconditionally. `confirmed` is now an
  optional parameter (default: not sent, like the reference client), so
  `addreviewer.maxWithoutConfirmation` applies normally unless the caller
  explicitly requests confirmed status.

- **Gerrit API parity fixes** — draft comments now send `unresolved`/`range`/
  embedded `` ```suggestion `` blocks and review comments forward `labels`;
  deleting a topic (204 empty body) no longer errors; `get_change_details`
  extracts bugs from the current revision; cherry-pick tools forward
  `keep_reviewers`/`allow_conflicts`/`allow_empty` and chain cherry-picks use
  the current revision SHA as `base`; `query_changes_by_date_and_filters`
  validates both dates and quotes the `message:` filter; bug extraction
  matches the reference implementation (footer `b/` ids, space-separated
  lists, case-insensitive inline `b/NNN`).

  The legacy `suggestion:`-prefixed `message` special case is removed — use
  the dedicated `suggestion` argument instead, which embeds a
  `` ```suggestion `` block.

- **`get_commit_message` works on Gerrit < 3.10** — when `GET /changes/{id}/message`
  (added in Gerrit 3.10) returns 404, the tool now falls back to
  `GET /changes/{id}/revisions/current/commit` and returns `CommitInfo.message`
  unchanged. Verbatim contract on 3.10+ is preserved.

- **`get_commit_message` returns the verbatim commit message** — the tool now
  reads `GET /changes/{id}/message` and returns `full_message` as-is, instead of
  a reformatted `CommitInfo` summary with synthetic headers and 8-character
  truncated parent SHAs.

- **`changes_submitted_together` accepts both Gerrit response shapes** — Gerrit's
  `GET /changes/{id}/submitted_together` returns either a bare JSON array of
  `ChangeInfo` (all changes visible) or an object with `changes` /
  `non_visible_changes` (some changes not visible). Previously the client only
  deserialized the object shape, so the tool failed with
  `JSON parse error: invalid type: map, expected a sequence` (as observed on
  change 35250). The response is now parsed via an untagged
  `SubmittedTogetherResponse` enum that accepts both forms and normalized to
  `SubmittedTogether` (the array form maps `non_visible_changes` to 0).

- **`publish_drafts` now actually publishes drafts** — the tool posts to Gerrit's
  "Set Review" endpoint (`POST /changes/{id}/revisions/current/review`) with
  `"drafts": "PUBLISH_ALL_REVISIONS"`, and now forwards the optional `message` and
  `labels` arguments. Previously the request body was empty and ignored the
  message/labels params; Gerrit defaults the `drafts` field to `KEEP` (see the
  `ReviewInput` source: *"If not set, the default is `KEEP`"*), so the endpoint
  returned success while leaving the draft comments unpublished ("false success").
  `PUBLISH_ALL_REVISIONS` (matching the reference Python client) publishes drafts
  from every revision of the change, not just the current one. The success
  message is only accurate now.

## [1.3.0] — 2026-08-19

### Added

- **`set_labels` tool** — set one or more label votes (e.g. `READY-FOR-CI: 1`,
  `TARGET: 3`) in a single `POST /changes/{id}/revisions/current/review` call,
  with an optional review `message` and no inline comment.

### Changed

- **rmcp upgraded to 3.1.3** (was 3.1.2) — client-side OAuth fixes (query-param
  resource matching, issuer state retention, discovery probe timeout).
- **Updated dependencies** to latest semver-compatible versions (h2, quinn-proto,
  rustls-webpki, uuid, futures, icu, etc.).

### Fixed

- **`gerrit_base_url` override now works on all write tools** — `create_change`,
  `set_ready_for_review`, `set_work_in_progress`, `set_topic`, `abandon_change`,
  `revert_change`, `revert_submission`, `submit_change`, `post_review_comment`,
  `post_draft_comment`, `delete_draft_comment`, `delete_draft_comments`,
  `publish_drafts`, `add_reviewer`, `cherry_pick_change`, and `cherry_pick_chain`
  now honor the `gerrit_base_url` parameter (previously declared but silently
  ignored). The parameter is now optional (`None` = configured server) on these
  tools, matching the read tools. All MCP tools now resolve the target server
  through a shared `resolve_repo` helper.
- **Container health restored** — `/healthz`, `/readyz`, `/metrics` are now public
  (token auth applies only to `/mcp`), and the Docker healthcheck resolves
  `127.0.0.1:${HEALTHCHECK_PORT}${HEALTHCHECK_PATH}` via runtime `ENV` vars
  (previously unset `ARG`s made the container report `unhealthy`).

## [1.2.0] — 2026-08-10

### Added

- **Read-only mode** (`READ_ONLY_MODE` env / `service.read_only` config) — disables
  all 16 write tools while keeping 12 read tools operational. Useful for CI pipelines,
  audit environments, or LLM agents that should only read Gerrit data.
- **Environment variable overrides for all configuration fields** — every setting in
  `config.toml` now has a corresponding env var (`GERRIT_URL`, `MCP_CACHE_ENABLED`,
  `MCP_RATE_LIMIT_RPS`, etc.). Sensitive credentials loaded indirectly via env var
  indirection (config specifies the env var name, code reads the value).
- **MCP endpoint Bearer token authentication** — `mcp_auth_token` config field +
  `MCP_AUTH_TOKEN` env var. When set, HTTP clients must include
  `Authorization: Bearer <token>`. Constant-time comparison prevents timing attacks.

### Changed

- **Refactored codebase**: split monolithic modules into focused files, wired
  Prometheus metrics (`tool_calls_total`, `tool_errors_total`, `queries_total`),
  switched cache from `DashMap`-based to `LRU` with TTL.
- **Unpinned reqwest version constraint** — allows semver-compatible updates
  without manual `Cargo.toml` changes.
- **Config and CI docs updated** for the env var override system.

### Fixed

- **`get_commit_message` endpoint** corrected — was hitting a wrong Gerrit API path.
- **`get_file_diff` handler** now respects the `gerrit_base_url` parameter
  (previously ignored, always routing through the default service).
- **`build_options_query`** and **`get_commit_message`** Gerrit API calls fixed
  for correct URL construction.
- **Topic and reviewer fields** now properly populated in change and detail models.
- **Multi-instance support**: per-URL Gerrit client cache for on-demand connections.
- **Default bind address** set to `127.0.0.1` (was `0.0.0.0`) for security.
- **`AuthMode` Debug output** no longer leaks secrets.
- **CI**: UPX binary compression for `aarch64` release binaries.
- **CI**: Dependabot target branch set to `dev`.

## [1.1.1] — 2026-08-09

### Changed

- **rmcp upgraded to 3.1.2** (was 3.0.1) — MCP protocol conformance fixes:
  stateless request routing for 2026-07-28, MRTR round-trip support,
  per-request protocol metadata validation, cancel-safe receive.

### Fixed

- **HTTP transport: disabled legacy session mode** via
  `StreamableHttpServerConfig::with_legacy_session_mode(false)`.
  rmcp 3.1.x requires this when using `NeverSessionManager` —
  otherwise all requests are routed through the legacy session
  creation path, which `NeverSessionManager` rejects.

### Added

- **Docker: UPX binary compression** for smaller image size (Dockerfile + CI release workflow).
- **CI: install-upx composite action** and UPX step in binary release builds.

### Changed

- **Updated 23 dependencies** to latest semver-compatible versions
  (base64, clap, thiserror, zerocopy, async-trait, aws-lc-rs, etc.).

## [1.1.0] — 2026-07-31

### Changed

- **rmcp upgraded to 3.0** (was 2.2) — MCP 2026-07-28 protocol support:
  stateless discovery, protocol negotiation, multi round-trip requests (MRTR).
  Tool return types handled automatically by `#[tool_router]` macro.
- **HTTP transport: swapped `LocalSessionManager` → `NeverSessionManager`**
  for fully stateless Streamable HTTP (no session tracking, no GET/DELETE).
- **Server announces both protocol versions**: 2026-07-28 (preferred) and
  2025-11-25 (legacy fallback) via `supported_protocol_versions()`.

## [1.0.0] — 2026-07-27

First stable release. 🚀

### MCP Tools (28 total)

- **Querying changes**: `query_changes`, `query_changes_by_date_and_filters`,
  `get_change_details`, `get_most_recent_cl`, `changes_submitted_together`
- **Change content**: `get_commit_message`, `list_change_files`, `get_file_diff`,
  `list_change_comments`, `list_draft_comments`, `get_bugs_from_cl`
- **Change lifecycle**: `create_change`, `set_ready_for_review`, `set_work_in_progress`,
  `set_topic`, `abandon_change`, `revert_change`, `revert_submission`, `submit_change`
- **Code review**: `add_reviewer`, `suggest_reviewers`, `post_review_comment`,
  `post_draft_comment`, `delete_draft_comment`, `delete_draft_comments`, `publish_drafts`
- **Cherry-pick**: `cherry_pick_change`, `cherry_pick_chain`

### Authentication

- Bearer token authentication
- HTTP Basic authentication (username + token)
- Git cookies (Netscape-format `.gitcookies`) support
- Host-based `AuthManager` for multi-instance deployments
- All credentials sourced from environment variables — never stored in config

### Transport

- **stdio** — local subprocess / Claude Desktop / `docker exec`
- **Streamable HTTP** — axum + rmcp for multi-client remote deployments
- **Both** — simultaneous stdio + HTTP for debugging
- DNS rebinding protection via `allowed_hosts`

### TLS

- rustls-based TLS (pure Rust, no OpenSSL dependency)
- System trust store integration via `rustls-native-certs`
- Custom CA certificate file or directory support
- Optional verification disable for trusted internal networks

### Caching & Rate Limiting

- In-memory TTL cache (`DashMap`-based) with configurable TTL and max entries
- Token-bucket rate limiting via `governor` (GCRA algorithm)
- Both applied transparently via `GerritService` decorator pattern

### Health & Metrics

- `GET /healthz` — liveness probe
- `GET /readyz` — readiness probe
- `GET /metrics` — Prometheus-formatted metrics (`uptime_seconds`, `tool_calls_total`,
  `tool_errors_total`, `queries_total`)

### Deployment

- Multi-stage Docker image (~35 MB, Alpine 3.24)
- Multi-arch support: `linux/amd64`, `linux/arm64`
- Docker Compose files for local build and Docker Hub images
- Read-only config volume, secrets via `config/.env`
- Air-gapped deployment guide

### Documentation

- Bilingual documentation (EN + RU): overview, installation, usage, architecture,
  development guide
- Bilingual README.md
- Annotated configuration example (`config/config.example.toml`)
- Contributing guide and security policy

### CI/CD

- GitHub Actions: format (`cargo fmt`), lint (`clippy -D warnings`), test, release build
- Multi-arch Docker release on tag push
- Pre-built images on Docker Hub (`rd2w/gerrit-mcp`)

### Testing

- 199 tests (unit, integration, MCP tool pipeline)
- Wiremock-based HTTP client integration tests
- `MockGerritRepository` for full pipeline testing

## [0.1.0] — 2026-07-26

Initial pre-release.
