# teams-cli

Rust CLI for Microsoft Teams — agent-first design via Microsoft Graph API.

## Build Commands

```bash
cargo build                          # Debug build
cargo build --release                # Release build
cargo check                          # Type check only
cargo test --all-targets             # All tests (unit + integration)
cargo test --lib --bins              # Unit tests only
cargo test --features integration    # Integration tests (needs auth)
cargo fmt -- --check                 # Check formatting
cargo clippy --all-targets -- -D warnings  # Lint
```

## Architecture

Single-crate Rust binary. Key modules:

- `src/main.rs` — Entry point, tracing init, config load, CLI dispatch
- `src/cli/` — Clap command definitions and handlers
  - `auth.rs` — login (PKCE, device code, client credentials), status, list, switch, logout, token
  - `team.rs` — list, get, create, update, delete, clone, archive, unarchive, members
  - `channel.rs` — list, get, create, update, delete, members
  - `message.rs` — send, list, get, reply, update, delete, undelete, react, unreact, pin, unpin; attachments list/download/delete (delete requires --yes and skips remote items)
  - `chat.rs` — list, get, create, hide, unhide, members
  - `presence.rs` — get, set, set-preferred, clear, clear-preferred, status, get-batch
  - `hold_presence.rs` — opt-in (`--hold-presence[=BOOL]` > `TEAMS_CLI_HOLD_PRESENCE` > profile `hold_presence`, default off): keeps the user Available during Graph commands (1h session, refreshed ≤ every 4 min per profile because Graph fades Available after 5, state under the config dir's `presence/`)
  - `search.rs` — messages, users, teams
  - `tag.rs` — list, get, create, delete, add-member, remove-member
  - `meeting.rs` — list, get, create, delete, join-url, attendance
  - `calendar.rs` — list, get, free, busy (read-only; needs `Calendars.Read`, not a default scope); `calendar_slots.rs` holds the time parsing and the free/busy arithmetic
  - `notification.rs` — send, send-to-team, send-to-chat
  - `app.rs` — list, install, uninstall
  - `tab.rs` — list, create, delete
  - `file.rs` — list, get, upload, download, delete, share
  - `subscribe.rs` — create, list, renew, delete
  - `listen.rs` — webhook listener entry point
  - `config_cmd.rs` — init, show, get, set, path
  - `user.rs` — me, get, list
- `src/api/` — Microsoft Graph HTTP client and endpoint wrappers
  - `client.rs` — GraphClient with retry/backoff, rate-limit handling, pagination; `build_http_client` builds every reqwest client
  - `tls.rs` — roots merged into the OS certificate verifier (rustls-platform-verifier): `SSL_CERT_FILE`/`SSL_CERT_DIR`, Mozilla's roots on Linux
  - `endpoints.rs` — URL builders for all Graph API endpoints
  - `teams.rs`, `channels.rs`, `messages.rs`, `chats.rs`, `presence.rs`, `search.rs`, `tags.rs`, `meetings.rs`, `calendar.rs`, `notifications.rs`, `apps.rs`, `files.rs`, `subscriptions.rs`, `users.rs`
- `src/models/` — Serde data models for Graph API resources
  - `team.rs`, `channel.rs`, `message.rs`, `chat.rs`, `presence.rs`, `search.rs`, `tag.rs`, `meeting.rs`, `calendar.rs`, `notification.rs`, `app.rs`, `file.rs`, `subscription.rs`, `member.rs`, `user.rs`, `common.rs`
- `src/listen/` — Webhook listener HTTP server
  - `mod.rs` — hyper server with Ctrl+C graceful shutdown
  - `handler.rs` — validation token echo, NDJSON notification output, health check
- `src/auth/` — Authentication flows and token management
  - `auth_code_pkce.rs` — Authorization Code + PKCE (browser flow)
  - `device_code.rs` — Device Code flow
  - `client_credentials.rs` — Client Credentials flow
  - `token.rs` — TokenInfo struct, expiry checking
  - `keyring.rs` — OS keyring storage (macOS Keychain, Windows Credential Manager, Linux Secret Service)
- `src/output/` — Output formatters (JSON envelope, human tables, plain text)
- `src/config.rs` — TOML config file management, profile/credential resolution
- `src/error.rs` — TeamsError enum with exit codes per PRD

## Key Design Patterns

### Output Contract
All commands emit a JSON envelope: `{ "success": bool, "data": ..., "metadata": { "request_id", "timestamp", "duration_ms" } }`.
Paged list results add `metadata.has_more` and, when true, `metadata.next_link`; human/plain output prints a stderr hint instead.
When stdout is a TTY, defaults to human-readable table format. When piped, defaults to JSON.
Plain list columns include keys from every row, with blank cells for absent values. Human message lists include a Subject column; absent message subjects remain omitted in JSON.

### Exit Codes
0=success, 1=general, 2=invalid input, 3=auth, 4=permission denied, 5=not found, 6=rate limited, 7=network, 8=server error, 10=config error

### Credential Resolution
CLI flags > env vars (TEAMS_CLI_CLIENT_ID, TEAMS_CLI_CLIENT_SECRET, TEAMS_CLI_TENANT_ID) > config file profiles

### Token Management
- Login stores tokens in OS keyring via `keyring` crate
- Subsequent commands load tokens from keyring — no re-login needed
- Multiple named profiles supported (--profile flag)
- Profile index tracked in keyring for `auth list`

### Graph API Client
- Chat attachment sharing is best-effort, including recipient lookup failures. Use object IDs only for recipients whose roster tenant matches the sender's; otherwise use email or warn about manual sharing.
- Automatic retry with exponential backoff on 429/5xx; a POST only on 429 or a failed connect, unless read-only (`post_read_only`)
- Respects `Retry-After` header (seconds or HTTP date, capped at 300s)
- Pagination via `@odata.nextLink` with `--all-pages` flag
- `$top` parameter for page size control

### Webhook Listener
- `teams listen --port 8080` starts a hyper HTTP server on 127.0.0.1 (`--bind` to change)
- Handles Graph subscription validation (echoes `?validationToken`) on `/`, `/webhook` and `/lifecycle`
- Outputs change notifications as NDJSON to stdout via a bounded queue and writer thread: 202 once queued, 503 when full
- `--client-state` / `TEAMS_CLI_CLIENT_STATE` drops notifications with another or no `clientState`; output strips `clientState` and adds `kind`
- Limits: 1 MiB body (413), 10s header and body deadlines, 64 connections
- Ctrl+C/SIGTERM: stop admitting (503), write out everything acknowledged; a second signal abandons it; unwritten acknowledged lines → count on stderr, exit 1
- Requires HTTPS via reverse proxy (ngrok) for production use

## Environment Variables
- `TEAMS_CLI_CLIENT_ID` — Azure AD application (client) ID
- `TEAMS_CLI_CLIENT_SECRET` — Azure AD client secret
- `TEAMS_CLI_TENANT_ID` — Azure AD tenant ID
- `TEAMS_CLI_ACCESS_TOKEN` — Pre-obtained access token
- `TEAMS_CLI_HOLD_PRESENCE` — boolish; `true` acts as `--hold-presence` (Graph commands hold presence Available, `src/cli/hold_presence.rs`), `false` overrides a profile's `hold_presence`
- `TEAMS_CLI_CLIENT_STATE` — clientState `teams listen` requires on notifications
- `TEAMS_CLI_TOKEN_STORE` — `keyring` (default) or `file` (0600 files under the config dir's `tokens/`)
- `HTTPS_PROXY` / `NO_PROXY` — proxy for HTTPS requests
- `SSL_CERT_FILE` / `SSL_CERT_DIR` — PEM roots merged on top of the OS verifier (`src/api/tls.rs`; on Linux the verifier also reads them in place of the system bundle, and Mozilla's roots are always merged); a bundle with nothing usable is `CONFIG_ERROR`
- `RUST_LOG` — Tracing filter level

## Config
- Config file: `~/.config/teams-cli/config.toml` (Linux) or `~/Library/Application Support/teams-cli/config.toml` (macOS); debug builds use `teams-cli-dev` in place of `teams-cli` for both the config directory and the keyring service (`config::NAMESPACE`, override with `TEAMS_CLI_BUILD_NAMESPACE` at build time)
- Profiles define client_id, tenant_id, auth_flow per account, and `hold_presence` (opt-in presence hold)
- Network section: timeout, max_retries, retry_backoff_base
- Output section: format, color, page_size
