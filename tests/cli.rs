use assert_cmd::Command;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use predicates::prelude::*;
use std::fs;
use std::io::Read;
use std::process::Stdio;

fn teams_process() -> std::process::Command {
    let mut cmd = std::process::Command::new(assert_cmd::cargo::cargo_bin!("teams"));
    cmd.env("TEAMS_CLI_DISABLE_KEYRING", "1");
    // Isolate tests from the developer's real environment: a configured
    // profile or exported credentials would otherwise change command output.
    // dirs resolves via $HOME on macOS and $XDG_CONFIG_HOME on Linux; Windows
    // uses the Known Folder API and is unaffected by these overrides.
    cmd.env("HOME", env!("CARGO_TARGET_TMPDIR"));
    cmd.env("XDG_CONFIG_HOME", env!("CARGO_TARGET_TMPDIR"));
    cmd.env_remove("TEAMS_CLI_PROFILE");
    cmd.env_remove("TEAMS_CLI_SCOPES");
    cmd.env_remove("TEAMS_CLI_CLIENT_ID");
    cmd.env_remove("TEAMS_CLI_CLIENT_SECRET");
    cmd.env_remove("TEAMS_CLI_TENANT_ID");
    cmd.env_remove("TEAMS_CLI_REDIRECT_URI");
    cmd.env_remove("TEAMS_CLI_ACCESS_TOKEN");
    cmd.env_remove("TEAMS_CLI_TOKEN_STORE");
    // Holding presence is off by default; a developer who turned it on must not
    // change what the tests send.
    cmd.env_remove("TEAMS_CLI_HOLD_PRESENCE");
    cmd
}

fn teams() -> Command {
    Command::from_std(teams_process())
}

/// `--order-by` is a clap value enum, so a wrong value fails at parse time,
/// before a token is resolved; the message has to name the value that exists.
#[test]
fn chat_list_rejects_an_unknown_order_before_it_needs_credentials() {
    teams()
        .args(["chat", "list", "--order-by", "updated"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("activity"));
}

/// The accepted orders are listed in `--help` (and so in shell completions).
#[test]
fn chat_list_help_lists_the_orders() {
    teams()
        .args(["chat", "list", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--order-by <ORDER_BY>").and(
                predicate::str::contains("activity")
                    .and(predicate::str::contains("Newest message first")),
            ),
        );
}

/// The expiration check is a clap `value_parser`, so it has to reject the value before anything
/// resolves a token or opens a connection. Testing the parser alone would not notice the
/// attribute being dropped.
#[test]
fn presence_set_rejects_a_bad_expiration_before_it_needs_credentials() {
    teams()
        .args([
            "presence",
            "set",
            "--availability",
            "Available",
            "--activity",
            "Available",
            "--expiration",
            "1h",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("is not an ISO 8601 duration"));

    teams()
        .args([
            "presence",
            "set",
            "--availability",
            "Available",
            "--activity",
            "Available",
            "--expiration",
            "PT10H",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("PT5M to PT4H"));
}

/// The activity is derived from the availability, so the only way to send a pair Graph rejects
/// is for the value parser to be dropped from the attribute; the checks below would notice.
#[test]
fn presence_set_preferred_rejects_bad_values_before_it_needs_credentials() {
    teams()
        .args(["presence", "set-preferred", "--availability", "InACall"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Available, Busy, DoNotDisturb, BeRightBack, Away, Offline",
        ));

    teams()
        .args([
            "presence",
            "set-preferred",
            "--availability",
            "Away",
            "--expiration",
            "8h",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("is not an ISO 8601 duration"));

    teams()
        .args([
            "presence",
            "set-preferred",
            "--availability",
            "Away",
            "--expiration",
            "P1DT",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("is not an ISO 8601 duration"));
}

#[test]
fn preferred_presence_writes_reject_app_only_auth_before_graph() {
    let payload = serde_json::json!({ "roles": ["Presence.ReadWrite.All"] });
    let token = format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(payload.to_string())
    );

    for args in [
        vec!["presence", "set-preferred", "--availability", "Away"],
        vec!["presence", "clear-preferred"],
    ] {
        teams()
            .args(args)
            .env("TEAMS_CLI_ACCESS_TOKEN", &token)
            .assert()
            .code(4)
            .stdout(
                predicate::str::contains("\"code\": \"PERMISSION_DENIED\"").and(
                    predicate::str::contains("requires delegated Microsoft Graph auth"),
                ),
            );
    }
}

#[test]
fn help_flag_works() {
    teams().arg("--help").assert().success().stdout(
        predicate::str::contains("Microsoft Teams CLI")
            .and(predicate::str::contains("auth"))
            .and(predicate::str::contains("user"))
            .and(predicate::str::contains("config"))
            .and(predicate::str::contains("team"))
            .and(predicate::str::contains("channel"))
            .and(predicate::str::contains("message"))
            .and(predicate::str::contains("chat"))
            .and(predicate::str::contains("presence"))
            .and(predicate::str::contains("search"))
            .and(predicate::str::contains("tag"))
            .and(predicate::str::contains("meeting"))
            .and(predicate::str::contains("notify"))
            .and(predicate::str::contains("app"))
            .and(predicate::str::contains("tab"))
            .and(predicate::str::contains("file"))
            .and(predicate::str::contains("subscribe"))
            .and(predicate::str::contains("listen")),
    );
}

#[test]
fn auth_status_without_login_exits_nonzero() {
    teams().args(["auth", "status"]).assert().code(1);
}

#[test]
fn auth_list_without_keyring_reports_no_profiles() {
    teams()
        .args(["auth", "list", "--output", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("\"profiles\": []")
                .and(predicate::str::contains("\"active\": \"default\"")),
        );
}

#[test]
fn auth_consent_url_uses_oso_default_client_id() {
    teams()
        .args(["auth", "consent-url", "--output", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("fba1b5d0-fdd0-4fe2-9729-9ccdc38f9595")
                .and(predicate::str::contains("v2.0/adminconsent"))
                .and(predicate::str::contains("scope="))
                .and(predicate::str::contains("redirect_uri="))
                .and(predicate::str::contains("ChatMessage.Send"))
                .and(predicate::str::contains("organizations"))
                .and(predicate::str::contains("ChannelMessage.Read.All").not()),
        );
}

#[test]
fn auth_login_help_documents_scopes_flag_and_env() {
    teams()
        .args(["auth", "login", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--scopes <SCOPES>")
                .and(predicate::str::contains("TEAMS_CLI_SCOPES")),
        );
}

#[test]
fn auth_login_help_documents_redirect_uri_flag_and_env() {
    teams()
        .args(["auth", "login", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--redirect-uri <REDIRECT_URI>")
                .and(predicate::str::contains("TEAMS_CLI_REDIRECT_URI")),
        );
}

#[test]
fn auth_consent_url_uses_the_default_redirect_uri() {
    teams()
        .args(["auth", "consent-url", "--output", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains(r#""redirect_uri": "http://localhost/callback""#).and(
                predicate::str::contains("redirect_uri=http%3A%2F%2Flocalhost%2Fcallback"),
            ),
        );
}

#[test]
fn auth_consent_url_uses_redirect_uri_flag() {
    teams()
        .args([
            "auth",
            "consent-url",
            "--redirect-uri",
            "http://localhost:8400",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains(r#""redirect_uri": "http://localhost:8400""#)
                .and(predicate::str::contains(
                    "redirect_uri=http%3A%2F%2Flocalhost%3A8400",
                ))
                .and(predicate::str::contains("%2Fcallback").not()),
        );
}

#[test]
fn auth_consent_url_uses_redirect_uri_env() {
    let mut cmd = teams();
    cmd.env("TEAMS_CLI_REDIRECT_URI", "http://127.0.0.1:9400");
    cmd.args(["auth", "consent-url", "--output", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            r#""redirect_uri": "http://127.0.0.1:9400""#,
        ));
}

#[test]
fn auth_consent_url_uses_profile_redirect_uri() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        r#"
[profiles.customer]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
redirect_uri = "http://localhost:9400"
"#,
    )
    .unwrap();

    teams()
        .args([
            "--config",
            path.to_str().unwrap(),
            "--profile",
            "customer",
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            r#""redirect_uri": "http://localhost:9400""#,
        ));

    teams()
        .args([
            "--config",
            path.to_str().unwrap(),
            "--profile",
            "customer",
            "auth",
            "consent-url",
            "--redirect-uri",
            "http://localhost:9500",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            r#""redirect_uri": "http://localhost:9500""#,
        ));
}

#[test]
fn auth_doctor_reports_redirect_uri() {
    teams()
        .args([
            "auth",
            "doctor",
            "--redirect-uri",
            "http://localhost:8400",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            r#""redirect_uri": "http://localhost:8400""#,
        ));
}

#[test]
fn auth_login_rejects_a_redirect_uri_that_is_not_loopback() {
    teams()
        .args(["auth", "login", "--redirect-uri", "http://10.0.0.1:8400"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("localhost"));
    teams()
        .args(["auth", "login", "--redirect-uri", "https://localhost:8400"])
        .assert()
        .code(2);
    teams()
        .args([
            "auth",
            "login",
            "--device-code",
            "--redirect-uri",
            "http://10.0.0.1:8400",
        ])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("localhost"));
}

#[test]
fn auth_help_shows_refresh_subcommand() {
    teams()
        .args(["auth", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("refresh"));
}

#[test]
fn auth_refresh_help_documents_scopes_flag_and_env() {
    teams()
        .args(["auth", "refresh", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--scopes <SCOPES>")
                .and(predicate::str::contains("TEAMS_CLI_SCOPES")),
        );
}

#[test]
fn auth_refresh_without_login_fails_with_auth_error() {
    teams()
        .args(["auth", "refresh", "--output", "json"])
        .assert()
        .code(3)
        .stdout(predicate::str::contains("auth login"));
}

#[test]
fn auth_consent_url_accepts_explicit_scopes() {
    teams()
        .args([
            "auth",
            "consent-url",
            "--scopes",
            "User.Read People.Read",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("People.Read").and(predicate::str::contains("offline_access")),
        );
}

#[test]
fn auth_consent_url_uses_profile_scopes_override() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        r#"
[profiles.customer]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
scopes = "User.Read People.Read TeamMember.Read.All offline_access"
"#,
    )
    .unwrap();

    teams()
        .args([
            "--config",
            path.to_str().unwrap(),
            "--profile",
            "customer",
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("People.Read")
                .and(predicate::str::contains("TeamMember.Read.All"))
                .and(predicate::str::contains(
                    "11111111-1111-1111-1111-111111111111",
                )),
        );
}

fn write_customer_profile_config(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        r#"
[profiles.customer]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
"#,
    )
    .unwrap();
    path
}

#[test]
fn profile_env_var_selects_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_customer_profile_config(&dir);

    teams()
        .env("TEAMS_CLI_PROFILE", "customer")
        .args([
            "--config",
            path.to_str().unwrap(),
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "11111111-1111-1111-1111-111111111111",
        ));
}

#[test]
fn profile_flag_beats_profile_env_var() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_customer_profile_config(&dir);

    // The env var points at the BYO profile; the flag selects the built-in
    // default profile, so the OSO public client id must win.
    teams()
        .env("TEAMS_CLI_PROFILE", "customer")
        .args([
            "--config",
            path.to_str().unwrap(),
            "--profile",
            "default",
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("fba1b5d0-fdd0-4fe2-9729-9ccdc38f9595")
                .and(predicate::str::contains("11111111-1111-1111-1111-111111111111").not()),
        );
}

#[test]
fn explicit_default_profile_ignores_config_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        r#"
[default]
profile = "customer"

[profiles.customer]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
"#,
    )
    .unwrap();

    // Without the flag the config default applies; with an explicit
    // --profile default the profile named "default" must be addressable.
    teams()
        .args([
            "--config",
            path.to_str().unwrap(),
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "11111111-1111-1111-1111-111111111111",
        ));

    teams()
        .args([
            "--config",
            path.to_str().unwrap(),
            "--profile",
            "default",
            "auth",
            "consent-url",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "fba1b5d0-fdd0-4fe2-9729-9ccdc38f9595",
        ));
}

#[test]
fn auth_doctor_reports_resolved_delegated_scopes() {
    teams()
        .args(["auth", "doctor", "--output", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"resolved_delegated_scopes\""));
}

#[test]
fn auth_doctor_reports_oso_default_without_login() {
    teams()
        .args(["auth", "doctor", "--output", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("\"auth_app\": \"oso\"")
                .and(predicate::str::contains("\"authenticated\": false")),
        );
}

#[test]
fn auth_doctor_reports_token_audience() {
    let payload = serde_json::json!({
        "aud": "https://graph.microsoft.com",
        "tid": "tenant-1",
        "scp": "User.Read"
    });
    let token = format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(payload.to_string())
    );

    teams()
        .args(["auth", "doctor", "--output", "json"])
        .env("TEAMS_CLI_ACCESS_TOKEN", token)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("https://graph.microsoft.com")
                .and(predicate::str::contains("\"is_graph_audience\": true")),
        );
}

#[test]
fn completions_generates_output() {
    teams()
        .args(["completions", "bash"])
        .assert()
        .success()
        .stdout(predicate::str::contains("teams"));
}

#[test]
fn closed_stdout_pipe_does_not_panic() {
    let mut child = teams_process()
        .args(["completions", "bash"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdout = child.stdout.take().unwrap();
    let mut first_byte = [0_u8; 1];
    stdout.read_exact(&mut first_byte).unwrap();
    drop(stdout);

    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "status: {}; stderr: {stderr}",
        output.status
    );
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
}

#[test]
fn unknown_subcommand_fails() {
    teams().arg("nonexistent").assert().failure();
}

#[test]
fn config_show_returns_valid_json_like_output() {
    teams()
        .args(["config", "show", "--output", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"success\": true"));
}

#[test]
fn config_init_respects_custom_config_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custom-config.toml");
    let path_str = path.to_str().unwrap();

    let assert = teams()
        .args(["--config", path_str, "--output", "json", "config", "init"])
        .assert()
        .success();
    let stdout: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(stdout["data"]["path"].as_str(), Some(path_str));

    assert!(path.exists());
}

#[test]
fn config_set_preserves_numeric_value_types() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let path_str = path.to_str().unwrap();

    teams()
        .args([
            "--config",
            path_str,
            "--output",
            "json",
            "config",
            "set",
            "network.timeout",
            "60",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"success\": true"));

    teams()
        .args([
            "--config",
            path_str,
            "--output",
            "json",
            "config",
            "get",
            "network.timeout",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"data\": 60"));
}

#[test]
fn config_output_format_is_honored_without_cli_output_flag() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let path_str = path.to_str().unwrap();
    fs::write(&path, "[output]\nformat = \"plain\"\n").unwrap();

    teams()
        .args(["--config", path_str, "config", "path"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("path:").and(predicate::str::contains("\"success\"").not()),
        );
}

// --- Phase 2: Team subcommand tests ---

#[test]
fn user_help_shows_subcommands() {
    teams().args(["user", "--help"]).assert().success().stdout(
        predicate::str::contains("me")
            .and(predicate::str::contains("get"))
            .and(predicate::str::contains("list"))
            .and(predicate::str::contains("resolve")),
    );
}

#[test]
fn user_resolve_help_shows_max_chats() {
    teams()
        .args(["user", "resolve", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--max-chats <MAX_CHATS>"));
}

#[test]
fn team_help_shows_subcommands() {
    teams().args(["team", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("get"))
            .and(predicate::str::contains("create"))
            .and(predicate::str::contains("delete"))
            .and(predicate::str::contains("clone"))
            .and(predicate::str::contains("archive"))
            .and(predicate::str::contains("members")),
    );
}

#[test]
fn channel_help_shows_subcommands() {
    teams()
        .args(["channel", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("list")
                .and(predicate::str::contains("get"))
                .and(predicate::str::contains("create"))
                .and(predicate::str::contains("delete"))
                .and(predicate::str::contains("members")),
        );
}

#[test]
fn message_help_shows_subcommands() {
    teams()
        .args(["message", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("send")
                .and(predicate::str::contains("list"))
                .and(predicate::str::contains("get"))
                .and(predicate::str::contains("reply"))
                .and(predicate::str::contains("react"))
                .and(predicate::str::contains("pin"))
                .and(predicate::str::contains("delete"))
                .and(predicate::str::contains("undelete")),
        );
}

#[test]
fn message_send_help_advertises_repeatable_mention_flag() {
    teams()
        .args(["message", "send", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--mention <USER>"));
}

#[test]
fn message_update_help_advertises_repeatable_mention_flag() {
    teams()
        .args(["message", "update", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--mention <USER>")
                .and(predicate::str::contains("(repeatable)"))
                .and(predicate::str::contains("[--mention <USER>]...")),
        );
}

/// Mention placement errors are invalid input (exit code 2), raised before
/// any request: here a token with no `--mention` to place.
#[test]
fn mention_token_without_mention_is_invalid_input() {
    for args in [
        vec![
            "message",
            "send",
            "--chat",
            "19:abc@thread.v2",
            "--body",
            "Hey {@0}",
        ],
        vec![
            "message",
            "update",
            "--chat",
            "19:abc@thread.v2",
            "1",
            "--body",
            "Hey {@}",
        ],
    ] {
        teams()
            .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-real-token")
            .args(&args)
            .args(["--output", "json"])
            .assert()
            .code(2)
            .stdout(
                predicate::str::contains("INVALID_INPUT")
                    .and(predicate::str::contains("no --mention")),
            );
    }
}

/// A token that no `--mention` can fill is caught before the flags are looked
/// up in Graph. The proxy points at a closed local port, so a lookup would end
/// as a network error (exit 7) instead of the usage error (exit 2).
#[test]
fn mention_token_typo_is_rejected_before_any_user_lookup() {
    let chat = ["--chat", "19:abc@thread.v2"];
    let channel = ["--team", "T", "--channel", "C"];
    for (args, expected) in [
        (
            [
                &["message", "send"][..],
                &chat,
                &["--mention", "a@example.com"],
            ]
            .concat(),
            "{@1} has no matching --mention",
        ),
        (
            [
                &["message", "reply", "--message-id", "P"][..],
                &channel,
                &["--mention", "a@example.com", "--mention", "b@example.com"],
            ]
            .concat(),
            "{@} is only for a single --mention",
        ),
        (
            [
                &["message", "update", "P", "--reply", "R"][..],
                &channel,
                &["--mention", "a@example.com"],
            ]
            .concat(),
            "{@1} has no matching --mention",
        ),
    ] {
        let body = if expected.starts_with("{@}") {
            "Hey {@}"
        } else {
            "Hey {@0} and {@1}"
        };
        teams()
            .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-real-token")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("https_proxy", "http://127.0.0.1:9")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .args(&args)
            .args(["--body", body, "--retry", "0", "--output", "json"])
            .assert()
            .code(2)
            .stdout(
                predicate::str::contains("INVALID_INPUT").and(predicate::str::contains(expected)),
            );
    }
}

#[test]
fn message_send_help_advertises_subject_flag() {
    teams()
        .args(["message", "send", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--subject <SUBJECT>"));
}

#[test]
fn help_json_includes_message_subject_flag() {
    let result = teams().arg("--help-json").assert().success();
    let help: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    let message = help["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "message")
        .unwrap();
    let send = message["subcommands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "send")
        .unwrap();
    assert!(send["flags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|flag| flag["name"] == "--subject"));
}

#[test]
fn message_send_rejects_subject_on_chat_messages() {
    teams()
        .args([
            "message",
            "send",
            "--chat",
            "19:chat@thread.v2",
            "--subject",
            "Release plan",
            "--body",
            "hi",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--subject"));
}

#[test]
fn message_send_rejects_subject_without_a_channel() {
    teams()
        .args([
            "message",
            "send",
            "--subject",
            "Release plan",
            "--body",
            "hi",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--subject"));
}

#[test]
fn message_send_rejects_quote_without_a_chat() {
    teams()
        .args([
            "message",
            "send",
            "--team",
            "team-1",
            "--channel",
            "19:channel@thread.tacv2",
            "--quote",
            "1790330813814",
            "--body",
            "hi",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--quote"));
}

/// `--quote` repeats to quote several chat messages in one reply; with
/// credentials absent the command gets past parsing to the auth error.
#[test]
fn message_send_accepts_repeated_quotes_before_authentication() {
    teams()
        .args([
            "message",
            "send",
            "--chat",
            "19:chat@thread.v2",
            "--quote",
            "1790667379654",
            "--quote",
            "1790667031882",
            "--body",
            "hi",
            "--output",
            "json",
        ])
        .assert()
        .code(3)
        .stdout(predicate::str::contains("auth login"));
}

#[test]
fn message_send_rejects_quote_with_both_chat_and_channel_targets() {
    teams()
        .args([
            "message",
            "send",
            "--chat",
            "19:chat@thread.v2",
            "--team",
            "team-1",
            "--channel",
            "19:channel@thread.tacv2",
            "--quote",
            "1790330813814",
            "--body",
            "hi",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--quote"));
}

#[test]
fn message_reply_help_advertises_repeatable_mention_flag() {
    teams()
        .args(["message", "reply", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--mention <USER>"));
}

#[test]
fn message_list_help_advertises_thread_replies_flag() {
    teams()
        .args(["message", "list", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--message-id <MESSAGE_ID>"));
}

#[test]
fn message_list_message_id_requires_channel() {
    teams()
        .args([
            "message",
            "list",
            "--team",
            "team-id",
            "--message-id",
            "1234",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--channel"));
}

#[test]
fn message_list_rejects_message_id_with_chat() {
    teams()
        .args([
            "message",
            "list",
            "--chat",
            "19:abc@thread.v2",
            "--channel",
            "channel-id",
            "--message-id",
            "1234",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn documented_chat_attachment_command_parses_before_authentication() {
    teams()
        .args([
            "message",
            "send",
            "--chat",
            "chat-id",
            "--attach",
            "example.txt",
            "--output",
            "json",
        ])
        .assert()
        .code(3)
        .stdout(predicate::str::contains("auth login"));
}

#[test]
fn message_delete_and_undelete_accept_chat_and_reply_targets() {
    for sub in ["delete", "undelete"] {
        teams()
            .args(["message", sub, "--help"])
            .assert()
            .success()
            .stdout(
                predicate::str::contains("--chat <CHAT>")
                    .and(predicate::str::contains("--reply <REPLY>"))
                    .and(predicate::str::contains("--message <MESSAGE>")),
            );
    }
}

#[test]
fn message_update_get_and_reactions_accept_reply_targets() {
    for sub in ["update", "get", "react", "unreact"] {
        teams()
            .args(["message", sub, "--help"])
            .assert()
            .success()
            .stdout(predicate::str::contains("--reply <REPLY>"));
    }
    teams()
        .args(["message", "update", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains(
                "teams message update (--team <TEAM> --channel <CHANNEL> [--reply <REPLY>] | --chat <CHAT>)",
            )
            .and(predicate::str::contains("--stdin")),
        );
}

/// Deletion must be confirmed explicitly. Without `--yes` the command is
/// refused before any token is resolved or request is sent, so the exit code
/// is 2 (not the auth error a bare environment would otherwise produce) and
/// the refusal arrives in the normal error envelope.
#[test]
fn message_delete_requires_yes() {
    teams()
        .args([
            "message",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "1700000000000",
            "--output",
            "json",
        ])
        .assert()
        .code(2)
        .stdout(
            predicate::str::contains("\"success\": false")
                .and(predicate::str::contains("INVALID_INPUT"))
                .and(predicate::str::contains("--yes")),
        );

    teams()
        .args([
            "message",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "1700000000000",
            "--output",
            "human",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--yes"));
}

#[test]
fn message_delete_rejects_incomplete_or_mixed_targets() {
    teams()
        .args(["message", "delete", "--team", "team-id", "1", "--yes"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--channel"));

    teams()
        .args([
            "message",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "--reply",
            "2",
            "1",
            "--yes",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));

    teams()
        .args(["message", "undelete", "--channel", "channel-id", "1"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--team"));
}

/// Like `message delete`, attachment deletion is refused without `--yes`
/// before any token is resolved, so the exit code is 2, not an auth error.
#[test]
fn message_attachments_delete_requires_yes() {
    teams()
        .args([
            "message",
            "attachments",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "--message",
            "1700000000000",
            "--index",
            "1",
            "--output",
            "json",
        ])
        .assert()
        .code(2)
        .stdout(
            predicate::str::contains("\"success\": false")
                .and(predicate::str::contains("INVALID_INPUT"))
                .and(predicate::str::contains("--yes")),
        );
}

#[test]
fn message_attachments_delete_rejects_incomplete_or_mixed_targets() {
    teams()
        .args([
            "message",
            "attachments",
            "delete",
            "--team",
            "team-id",
            "--message",
            "1",
            "--yes",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--channel"));

    teams()
        .args([
            "message",
            "attachments",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "--team",
            "team-id",
            "--channel",
            "channel-id",
            "--message",
            "1",
            "--yes",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));

    teams()
        .args([
            "message",
            "attachments",
            "delete",
            "--chat",
            "19:abc@thread.v2",
            "--reply",
            "2",
            "--message",
            "1",
            "--yes",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));

    teams()
        .args([
            "message",
            "attachments",
            "delete",
            "--message",
            "1",
            "--yes",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--chat"));
}

#[test]
fn message_documented_flags_are_available() {
    teams()
        .args(["message", "get", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--message <MESSAGE>"));

    teams()
        .args(["message", "react", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--reaction <REACTION>"));

    // In a chat the pinned-message ID is the message ID, so unpin takes the
    // same `--message` as pin and keeps `--pinned-message-id` as an alias.
    teams()
        .args(["message", "unpin", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--message <MESSAGE>")
                .and(predicate::str::contains("--pinned-message-id")),
        );
}

/// Graph pins messages in chats only, so pin and unpin advertise `--chat` and
/// hide the channel flags they keep for the explanation below.
#[test]
fn message_pin_and_unpin_target_chats() {
    for sub in ["pin", "unpin"] {
        teams()
            .args(["message", sub, "--help"])
            .assert()
            .success()
            .stdout(
                predicate::str::contains(format!(
                    "teams message {sub} --chat <CHAT> (MESSAGE_ID | --message <MESSAGE>)"
                ))
                .and(predicate::str::contains("--team").not())
                .and(predicate::str::contains("--channel").not()),
            );
    }
}

/// The channel `pinnedMessages` route does not exist in Graph (400 "Resource
/// not found for the segment"), so a channel pin is refused with an
/// explanation before any token is needed: no credentials are set here.
#[test]
fn channel_pin_is_refused_before_credentials() {
    for args in [
        &["pin", "--team", "T", "--channel", "C", "M"][..],
        &["unpin", "--team", "T", "--channel", "C", "M"],
        &["pin", "--team", "T", "M"],
    ] {
        teams()
            .arg("message")
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(2)
            .stdout(
                predicate::str::contains("INVALID_INPUT")
                    .and(predicate::str::contains("only in chats"))
                    .and(predicate::str::contains("--chat CHAT_ID")),
            );
    }
}

#[test]
fn message_get_accepts_chat_targets() {
    teams()
        .args(["message", "get", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "teams message get (--team <TEAM> --channel <CHANNEL> [--reply <REPLY>] | --chat <CHAT>)",
        ));
    // A reply exists only in a channel thread.
    teams()
        .args(["message", "get", "--chat", "19:x", "--reply", "R", "P"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn message_reactions_accept_chat() {
    for sub in ["react", "unreact"] {
        teams()
            .args(["message", sub, "--help"])
            .assert()
            .success()
            .stdout(
                predicate::str::contains("--chat <CHAT>").and(predicate::str::contains("emoji")),
            );
    }
}

#[test]
fn message_react_rejects_incomplete_target() {
    for args in [
        vec!["message", "react", "--message-id", "1", "eyes"],
        vec![
            "message",
            "react",
            "--team",
            "team-id",
            "--message-id",
            "1",
            "eyes",
        ],
        vec![
            "message",
            "unreact",
            "--channel",
            "channel-id",
            "--message-id",
            "1",
            "eyes",
        ],
    ] {
        teams()
            .args(&args)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("required"));
    }
}

#[test]
fn message_react_rejects_chat_with_team() {
    teams()
        .args([
            "message",
            "react",
            "--chat",
            "19:abc@thread.v2",
            "--team",
            "team-id",
            "--message-id",
            "1",
            "eyes",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn chat_help_shows_subcommands() {
    teams().args(["chat", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("get"))
            .and(predicate::str::contains("create"))
            .and(predicate::str::contains("hide"))
            .and(predicate::str::contains("unhide"))
            .and(predicate::str::contains("members")),
    );
}

#[test]
fn team_unknown_subcommand_fails() {
    teams().args(["team", "nonexistent"]).assert().failure();
}

#[test]
fn channel_unknown_subcommand_fails() {
    teams().args(["channel", "nonexistent"]).assert().failure();
}

#[test]
fn message_unknown_subcommand_fails() {
    teams().args(["message", "nonexistent"]).assert().failure();
}

#[test]
fn chat_unknown_subcommand_fails() {
    teams().args(["chat", "nonexistent"]).assert().failure();
}

// --- Phase 3: Presence & Search subcommand tests ---

#[test]
fn presence_help_shows_subcommands() {
    teams()
        .args(["presence", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("get")
                .and(predicate::str::contains("set"))
                .and(predicate::str::contains("set-preferred"))
                .and(predicate::str::contains("clear"))
                .and(predicate::str::contains("clear-preferred"))
                .and(predicate::str::contains("status")),
        );
}

#[test]
fn presence_documented_batch_command_is_available() {
    teams()
        .args(["presence", "get-batch", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--user-ids <USER_IDS>"));
}

#[test]
fn search_help_shows_subcommands() {
    teams()
        .args(["search", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("messages")
                .and(predicate::str::contains("users"))
                .and(predicate::str::contains("teams")),
        );
}

#[test]
fn search_documented_query_flag_is_available() {
    teams()
        .args(["search", "messages", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--query <QUERY>"));
}

#[test]
fn presence_unknown_subcommand_fails() {
    teams().args(["presence", "nonexistent"]).assert().failure();
}

#[test]
fn search_unknown_subcommand_fails() {
    teams().args(["search", "nonexistent"]).assert().failure();
}

// --- Phase 4: Tags, Meetings, Notifications, Apps, Tabs, Files ---

#[test]
fn tag_help_shows_subcommands() {
    teams().args(["tag", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("get"))
            .and(predicate::str::contains("create"))
            .and(predicate::str::contains("delete"))
            .and(predicate::str::contains("add-member"))
            .and(predicate::str::contains("remove-member")),
    );
}

#[test]
fn meeting_help_shows_subcommands() {
    teams()
        .args(["meeting", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("list")
                .and(predicate::str::contains("get"))
                .and(predicate::str::contains("create"))
                .and(predicate::str::contains("delete"))
                .and(predicate::str::contains("join-url"))
                .and(predicate::str::contains("attendance")),
        );
}

#[test]
fn notify_help_shows_subcommands() {
    teams()
        .args(["notify", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("send")
                .and(predicate::str::contains("send-to-team"))
                .and(predicate::str::contains("send-to-chat")),
        );
}

#[test]
fn app_help_shows_subcommands() {
    teams().args(["app", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("install"))
            .and(predicate::str::contains("uninstall")),
    );
}

#[test]
fn tab_help_shows_subcommands() {
    teams().args(["tab", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("create"))
            .and(predicate::str::contains("delete")),
    );
}

#[test]
fn file_help_shows_subcommands() {
    teams().args(["file", "--help"]).assert().success().stdout(
        predicate::str::contains("list")
            .and(predicate::str::contains("get"))
            .and(predicate::str::contains("upload"))
            .and(predicate::str::contains("download"))
            .and(predicate::str::contains("delete"))
            .and(predicate::str::contains("share")),
    );
}

#[test]
fn file_download_uses_path_without_shadowing_global_output() {
    teams()
        .args(["file", "download", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--path <PATH>")
                .and(predicate::str::contains("-o, --output <OUTPUT>")),
        );
}

#[test]
fn tag_unknown_subcommand_fails() {
    teams().args(["tag", "nonexistent"]).assert().failure();
}

#[test]
fn meeting_unknown_subcommand_fails() {
    teams().args(["meeting", "nonexistent"]).assert().failure();
}

#[test]
fn notify_unknown_subcommand_fails() {
    teams().args(["notify", "nonexistent"]).assert().failure();
}

#[test]
fn app_unknown_subcommand_fails() {
    teams().args(["app", "nonexistent"]).assert().failure();
}

#[test]
fn tab_unknown_subcommand_fails() {
    teams().args(["tab", "nonexistent"]).assert().failure();
}

#[test]
fn file_unknown_subcommand_fails() {
    teams().args(["file", "nonexistent"]).assert().failure();
}

// --- Phase 5: Subscribe & Listen ---

#[test]
fn subscribe_help_shows_subcommands() {
    teams()
        .args(["subscribe", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("create")
                .and(predicate::str::contains("list"))
                .and(predicate::str::contains("renew"))
                .and(predicate::str::contains("delete")),
        );
}

#[test]
fn subscribe_create_help_shows_lifecycle_url() {
    teams()
        .args(["subscribe", "create", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--lifecycle-url"));
}

#[test]
fn listen_help_shows_options() {
    teams()
        .args(["listen", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--port"));
}

#[test]
fn subscribe_unknown_subcommand_fails() {
    teams()
        .args(["subscribe", "nonexistent"])
        .assert()
        .failure();
}

#[test]
fn message_update_accepts_chat_target() {
    teams()
        .args(["message", "update", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--chat")
                .and(predicate::str::contains("for chat messages"))
                .and(predicate::str::contains("for channel messages")),
        );
}

#[test]
fn message_update_without_a_target_is_rejected() {
    teams()
        .args(["message", "update", "1234", "--body", "x"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--chat"));
}

#[test]
fn message_update_rejects_mixing_chat_and_channel_targets() {
    teams()
        .args([
            "message",
            "update",
            "1234",
            "--body",
            "x",
            "--chat",
            "19:abc@thread.v2",
            "--team",
            "team-id",
            "--channel",
            "channel-id",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn message_update_requires_channel_alongside_team() {
    teams()
        .args([
            "message", "update", "1234", "--body", "x", "--team", "team-id",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--channel"));
}

/// A mistyped `TEAMS_CLI_TOKEN_STORE` is refused before any command runs, in
/// the error envelope with exit code 2, naming the variable.
#[test]
fn unknown_token_store_is_invalid_input_not_an_auth_error() {
    for args in [["chat", "list"], ["auth", "list"]] {
        teams()
            .env("TEAMS_CLI_TOKEN_STORE", "flie")
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(2)
            .stdout(
                predicate::str::contains("INVALID_INPUT")
                    .and(predicate::str::contains("TEAMS_CLI_TOKEN_STORE=flie"))
                    .and(predicate::str::contains("`file`")),
            );
    }
}

/// With `TEAMS_CLI_TOKEN_STORE=file` the CLI finds a profile's token under the
/// config directory's `tokens/` and `auth logout` removes it, without touching
/// the OS keyring. Not on Windows, whose config directory ignores `HOME`.
#[cfg(not(windows))]
#[test]
fn file_token_store_lists_and_logs_out_a_profile() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config_path = teams()
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .args(["config", "path", "--output", "json"])
        .output()
        .unwrap();
    let config_path: serde_json::Value = serde_json::from_slice(&config_path.stdout).unwrap();
    let config_path = std::path::PathBuf::from(config_path["data"]["path"].as_str().unwrap());
    assert!(config_path.starts_with(home.path()));
    let tokens = config_path.parent().unwrap().join("tokens");
    fs::create_dir_all(&tokens).unwrap();
    fs::write(tokens.join("profile-index"), r#"["work"]"#).unwrap();
    fs::write(
        tokens.join("work.token"),
        r#"{"access_token":"not-a-jwt","token_type":"Bearer","profile":"work"}"#,
    )
    .unwrap();

    let file_store = || {
        let mut cmd = teams();
        cmd.env_remove("TEAMS_CLI_DISABLE_KEYRING")
            .env("TEAMS_CLI_TOKEN_STORE", "file")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path());
        cmd
    };

    file_store()
        .args(["auth", "list", "--output", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains(r#""name": "work""#));

    file_store()
        .args(["auth", "logout", "--profile", "work", "--output", "json"])
        .assert()
        .success();
    assert!(!tokens.join("work.token").exists());
    assert_eq!(
        fs::read_to_string(tokens.join("profile-index")).unwrap(),
        "[]"
    );
}

/// A new profile name is limited to `A-Z a-z 0-9 . _ -`: the file token
/// store maps `/` to `.`, so `customer/a` would share `customer.a`'s token.
/// Each way a name can be created refuses it as invalid input and writes
/// nothing.
#[test]
fn an_invalid_new_profile_name_is_refused() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config_path = dir.path().join("config.toml");
    let config = config_path.to_str().unwrap();
    let refused = |cmd: &mut Command| {
        cmd.args(["--config", config, "--output", "json"])
            .assert()
            .code(2)
            .stdout(
                predicate::str::contains("INVALID_INPUT")
                    .and(predicate::str::contains("Invalid profile name")),
            );
    };
    let login = ["auth", "login", "--client-credentials"];
    let long = "x".repeat(65);
    for name in ["customer/a", "a:b", "..", "", long.as_str()] {
        refused(teams().args(["--profile", name]).args(login));
    }
    refused(teams().env("TEAMS_CLI_PROFILE", "customer/a").args(login));
    refused(teams().args(["config", "set", "profiles.customer/a.tenant_id", "t"]));
    refused(teams().args(["config", "set", "default.profile", "customer/a"]));
    assert!(!config_path.exists());
}

/// A valid name gets past the name check; this login then stops for want of
/// a client secret, before any network call.
#[test]
fn a_valid_new_profile_name_is_accepted() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config_path = dir.path().join("config.toml");
    let config = config_path.to_str().unwrap();
    for name in ["customer.a", "work_2-B"] {
        teams()
            .args(["--config", config, "--output", "json", "--profile", name])
            .args(["auth", "login", "--client-credentials"])
            .args(["--client-id", "app-1", "--tenant-id", "tenant-1"])
            .assert()
            .code(2)
            .stdout(predicate::str::contains("Client secret is required"));
    }
    teams()
        .args(["--config", config, "--output", "json"])
        .args(["config", "set", "profiles.customer-a.tenant_id", "t"])
        .assert()
        .success();
}

/// A profile created before names were limited keeps working: it loads from
/// the config, can be edited and signed in to again.
#[test]
fn a_legacy_profile_name_in_the_config_keeps_working() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config_path = dir.path().join("config.toml");
    let config = config_path.to_str().unwrap();
    fs::write(
        &config_path,
        r#"[default]
profile = "customer/a"

[profiles."customer/a"]
client_id = "app-1"
tenant_id = "tenant-1"
"#,
    )
    .unwrap();
    teams()
        .args(["--config", config, "--output", "json", "config", "profiles"])
        .assert()
        .success()
        .stdout(predicate::str::contains("customer/a"));
    teams()
        .args(["--config", config, "--output", "json"])
        .args(["config", "set", "profiles.customer/a.tenant_id", "tenant-2"])
        .assert()
        .success();
    // Resolved from `default.profile`, and again given explicitly.
    for profile in [&[][..], &["--profile", "customer/a"][..]] {
        teams()
            .args(["--config", config, "--output", "json"])
            .args(profile)
            .args(["auth", "login", "--client-credentials"])
            .assert()
            .code(2)
            .stdout(predicate::str::contains("Client secret is required"));
    }
}

/// A legacy name known only from the file store's profile index also keeps
/// working. Not on Windows, whose config directory ignores `HOME`.
#[cfg(not(windows))]
#[test]
fn a_legacy_profile_name_in_the_token_index_keeps_working() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file_store = || {
        let mut cmd = teams();
        cmd.env_remove("TEAMS_CLI_DISABLE_KEYRING")
            .env("TEAMS_CLI_TOKEN_STORE", "file")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path());
        cmd
    };
    let output = file_store()
        .args(["config", "path", "--output", "json"])
        .output()
        .unwrap();
    let output: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let config_path = std::path::PathBuf::from(output["data"]["path"].as_str().unwrap());
    assert!(config_path.starts_with(home.path()));
    let tokens = config_path.parent().unwrap().join("tokens");
    fs::create_dir_all(&tokens).unwrap();
    fs::write(tokens.join("profile-index"), r#"["customer/a"]"#).unwrap();

    for (name, expected) in [
        ("customer/a", "Client secret is required"),
        ("customer/b", "Invalid profile name"),
        (
            "customer.a",
            "would share a token file with profile 'customer/a'",
        ),
    ] {
        file_store()
            .args(["--profile", name, "--output", "json"])
            .args(["auth", "login", "--client-credentials"])
            .args(["--client-id", "app-1", "--tenant-id", "tenant-1"])
            .assert()
            .code(2)
            .stdout(predicate::str::contains(expected));
    }
}

/// `--help` names the environment variable a client secret can come from, but
/// never prints the secret itself, which would put it in a terminal
/// scrollback, a pasted bug report or an agent transcript.
#[test]
fn login_help_does_not_print_the_client_secret() {
    teams()
        .env("TEAMS_CLI_CLIENT_SECRET", "sentinel-secret-value")
        .args(["auth", "login", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("TEAMS_CLI_CLIENT_SECRET")
                .and(predicate::str::contains("sentinel-secret-value").not()),
        );
}

/// The integration tests run the binary cargo built for them, so its storage
/// namespace follows the same rule as the crate: the build-time override if
/// one is set, otherwise the development namespace for a debug build.
fn expected_namespace() -> &'static str {
    match option_env!("TEAMS_CLI_BUILD_NAMESPACE") {
        Some(namespace) => namespace,
        None if cfg!(debug_assertions) => "teams-cli-dev",
        None => "teams-cli",
    }
}

/// `teams --version` names a non-release storage namespace, so a person or an
/// agent can tell which tokens and config a binary uses without opening the
/// keyring.
#[test]
fn version_reports_a_non_release_storage_namespace() {
    let namespace = expected_namespace();
    let version = format!("teams {}", env!("CARGO_PKG_VERSION"));
    let expected = if namespace == "teams-cli" {
        format!("{version}\n")
    } else {
        format!("{version} (storage namespace {namespace})\n")
    };
    teams().arg("--version").assert().success().stdout(expected);
}

/// `config path` reports the namespace, and the config file sits in a
/// directory named after it.
#[test]
fn config_path_reports_the_storage_namespace() {
    let namespace = expected_namespace();
    let result = teams()
        .args(["config", "path", "--output", "json"])
        .assert()
        .success();
    let data: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(data["data"]["namespace"], namespace);
    let path = std::path::PathBuf::from(data["data"]["path"].as_str().unwrap());
    assert_eq!(path.parent().unwrap().file_name().unwrap(), namespace);
}

/// A command that finds no token names the storage namespace it looked in when
/// that is not the release one, so a developer whose debug build cannot see
/// the installed release's login is told why instead of only "log in".
#[test]
fn missing_token_names_a_non_release_storage_namespace() {
    let namespace = expected_namespace();
    let result = teams()
        .args(["user", "me", "--output", "json"])
        .assert()
        .code(3);
    let output: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    let message = output["error"]["message"].as_str().unwrap();
    assert!(message.contains("Not authenticated."), "{message}");
    assert_eq!(
        message.contains(&format!("storage namespace `{namespace}`")),
        namespace != "teams-cli",
        "{message}"
    );
}

/// The client and tenant IDs are saved only after a login succeeds. A login
/// refused before it signs in, here for want of a client secret, leaves the
/// config file untouched.
#[test]
fn a_failed_login_does_not_save_the_given_ids() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config_path = dir.path().join("config.toml");
    teams()
        .args(["--config", config_path.to_str().unwrap()])
        .args(["auth", "login", "--client-credentials"])
        .args(["--client-id", "app-1", "--tenant-id", "tenant-1"])
        .args(["--output", "json"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("Client secret is required"));
    assert!(!config_path.exists());
}

/// A `teams` command factory using the file token store under `home`, and
/// that store's `tokens/` directory, created. Not on Windows, whose config
/// directory ignores `HOME`.
#[cfg(not(windows))]
fn file_store_in(home: &std::path::Path) -> (impl Fn() -> Command + '_, std::path::PathBuf) {
    let output = teams()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .args(["config", "path", "--output", "json"])
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let config_path = std::path::PathBuf::from(data["data"]["path"].as_str().unwrap());
    assert!(config_path.starts_with(home));
    let tokens = config_path.parent().unwrap().join("tokens");
    fs::create_dir_all(&tokens).unwrap();
    let cmd = move || {
        let mut cmd = teams();
        cmd.env_remove("TEAMS_CLI_DISABLE_KEYRING")
            .env("TEAMS_CLI_TOKEN_STORE", "file")
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home);
        cmd
    };
    (cmd, tokens)
}

/// A corrupt profile index is an error (exit code 10), never an empty list:
/// `auth list` must not report no profiles, `logout --all` must not report
/// "0 profile(s)" as a success, and none of them may rewrite the index.
#[cfg(not(windows))]
#[test]
fn corrupt_profile_index_is_a_storage_error_and_left_untouched() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (file_store, tokens) = file_store_in(home.path());
    let index = tokens.join("profile-index");
    fs::write(&index, "not json").unwrap();

    for args in [
        &["auth", "list"][..],
        &["auth", "logout", "--all"],
        &["auth", "logout", "--profile", "work"],
    ] {
        file_store()
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(10)
            .stdout(
                predicate::str::contains("KEYRING_ERROR")
                    .and(predicate::str::contains("profile index")),
            );
        assert_eq!(fs::read_to_string(&index).unwrap(), "not json", "{args:?}");
    }
}

/// An index that exists but cannot be read is an error too, not "no profiles".
#[cfg(not(windows))]
#[test]
fn unreadable_profile_index_is_a_storage_error() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (file_store, tokens) = file_store_in(home.path());
    // a directory where the index file belongs: reading it fails, but not as
    // "not found"
    fs::create_dir(tokens.join("profile-index")).unwrap();

    for args in [&["auth", "list"][..], &["auth", "logout", "--all"]] {
        file_store()
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(10)
            .stdout(predicate::str::contains("KEYRING_ERROR"));
    }
}

/// Only a token that is not stored at all means "not authenticated" (exit
/// code 3). A token the store holds but cannot read is a storage error (exit
/// code 10) naming the cause, so the caller is not sent to log in again.
#[cfg(not(windows))]
#[test]
fn absent_token_is_auth_error_but_unreadable_token_is_storage_error() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (file_store, tokens) = file_store_in(home.path());
    let token = tokens.join("work.token");

    file_store()
        .args(["--profile", "work", "user", "me", "--output", "json"])
        .assert()
        .code(3)
        .stdout(predicate::str::contains("Not authenticated."));

    fs::create_dir(&token).unwrap();
    file_store()
        .args(["--profile", "work", "user", "me", "--output", "json"])
        .assert()
        .code(10)
        .stdout(
            predicate::str::contains("KEYRING_ERROR")
                .and(predicate::str::contains("Failed to retrieve token"))
                .and(predicate::str::contains("Not authenticated").not()),
        );

    fs::remove_dir(&token).unwrap();
    fs::write(&token, "not json").unwrap();
    file_store()
        .args(["--profile", "work", "auth", "refresh", "--output", "json"])
        .assert()
        .code(10)
        .stdout(predicate::str::contains("Failed to parse stored token"));
}

/// The default config path under `home`, as `config path` reports it.
#[cfg(not(windows))]
fn default_config_path_in(home: &std::path::Path) -> std::path::PathBuf {
    let output = teams()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .args(["config", "path", "--output", "json"])
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["data"]["source"], "default");
    std::path::PathBuf::from(data["data"]["path"].as_str().unwrap())
}

/// `config path` reports the `--config` file when one is given.
#[test]
fn config_path_reports_the_config_flag() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("customer.toml");
    let result = teams()
        .args(["--config", path.to_str().unwrap()])
        .args(["config", "path", "--output", "json"])
        .assert()
        .success();
    let data: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(data["data"]["path"], path.to_str().unwrap());
    assert_eq!(data["data"]["source"], "flag");
    assert_eq!(data["data"]["exists"], false);
}

/// `auth switch --config F` records the profile in F and leaves the default
/// config alone. Not on Windows, whose config directory ignores `HOME`.
#[cfg(not(windows))]
#[test]
fn auth_switch_saves_to_the_config_flag() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let default_path = default_config_path_in(home.path());
    assert!(default_path.starts_with(home.path()));
    let dir = tempfile::tempdir().unwrap();
    let path = write_customer_profile_config(&dir);

    teams()
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-jwt")
        .args(["--config", path.to_str().unwrap()])
        .args(["auth", "switch", "customer", "--output", "json"])
        .assert()
        .success();

    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("profile = \"customer\""), "{saved}");
    assert!(saved.contains("11111111-1111-1111-1111-111111111111"));
    assert!(!default_path.exists());
}

/// A switch that cannot be saved fails with a config error instead of
/// reporting success.
#[test]
fn auth_switch_fails_when_the_config_cannot_be_saved() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let not_a_dir = dir.path().join("file");
    fs::write(&not_a_dir, "").unwrap();
    let path = not_a_dir.join("config.toml");

    teams()
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-jwt")
        .args(["--config", path.to_str().unwrap()])
        .args(["auth", "switch", "customer", "--output", "json"])
        .assert()
        .code(10)
        .stdout(predicate::str::contains("\"success\": false"));
}

/// `auth status` names the signed-in user and tenant at the top level, as
/// `auth list` does, not only inside `token_diagnostics`.
#[test]
fn auth_status_reports_user_and_tenant() {
    use base64::Engine as _;
    let b64 = |v: serde_json::Value| {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
    };
    let jwt = format!(
        "{}.{}.sig",
        b64(serde_json::json!({ "alg": "none" })),
        b64(serde_json::json!({
            "preferred_username": "a@contoso.com",
            "tid": "tenant-1",
            "aud": "https://graph.microsoft.com",
            "exp": 4_102_444_800u64
        }))
    );
    let output = teams()
        .env("TEAMS_CLI_ACCESS_TOKEN", jwt)
        .args(["auth", "status", "--output", "json"])
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["data"]["user"], "a@contoso.com", "{data}");
    assert_eq!(data["data"]["tenant_id"], "tenant-1");
}

/// `auth status` reports an unreadable token store as a storage error (exit
/// 10), and only a profile with no token as signed out (exit 1).
#[cfg(not(windows))]
#[test]
fn auth_status_reports_an_unreadable_store_as_a_storage_error() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (file_store, tokens) = file_store_in(home.path());

    let output = file_store()
        .args(["auth", "status", "--output", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["data"]["authenticated"], false);
    assert!(
        data["data"]["reason"]
            .as_str()
            .unwrap()
            .contains("Not authenticated"),
        "{data}"
    );

    fs::create_dir_all(tokens.join("default.token")).unwrap();
    file_store()
        .args(["auth", "status", "--output", "json"])
        .assert()
        .code(10)
        .stdout(predicate::str::contains("KEYRING_ERROR"));
}

/// A proxy that inspects TLS, the way corporate networks run them: it answers `CONNECT`, then
/// terminates TLS itself with a certificate for the requested host signed by its own root, which
/// no public trust store contains. From [`InspectingProxy::start`], a request that gets through
/// the handshake is answered with Graph's 401, so a CLI that trusts the root exits 3 and one that
/// does not exits 7. [`InspectingProxy::answering`] lets a test play Graph instead.
struct InspectingProxy {
    url: String,
    root_pem: String,
    requests: std::sync::Arc<std::sync::Mutex<Vec<ProxiedRequest>>>,
}

/// A request that reached [`InspectingProxy`] inside TLS.
#[derive(Clone, Debug)]
struct ProxiedRequest {
    /// The request line, such as `GET /v1.0/me HTTP/1.1`.
    line: String,
    body: String,
}

/// A whole HTTP/1.1 response for [`InspectingProxy::answering`]. Each proxied connection carries
/// one request, so the response closes it.
fn http_reply(status: &str, headers: &[(&str, &str)], body: &str) -> String {
    let mut reply = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        reply.push_str(&format!("{name}: {value}\r\n"));
    }
    reply.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    reply
}

impl InspectingProxy {
    fn start() -> Self {
        Self::answering(|_| {
            http_reply(
                "401 Unauthorized",
                &[("Content-Type", "application/json")],
                r#"{"error":{"code":"InvalidAuthenticationToken","message":"Access token validation failure."}}"#,
            )
        })
    }

    /// Answers each request that gets through TLS with `reply(request)`, an HTTP response such
    /// as [`http_reply`] builds.
    fn answering(reply: impl Fn(&ProxiedRequest) -> String + Send + 'static) -> Self {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        let root_key = rcgen::KeyPair::generate().unwrap();
        let mut root_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        root_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        root_params.key_usages = vec![
            rcgen::KeyUsagePurpose::KeyCertSign,
            rcgen::KeyUsagePurpose::CrlSign,
        ];
        root_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "teams-cli test inspecting proxy");
        let root = root_params.self_signed(&root_key).unwrap();
        let issuer = rcgen::Issuer::new(root_params, root_key);

        let leaf_key = rcgen::KeyPair::generate().unwrap();
        let mut leaf_params = rcgen::CertificateParams::new(vec![
            "graph.microsoft.com".to_string(),
            "login.microsoftonline.com".to_string(),
        ])
        .unwrap();
        leaf_params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        let leaf = leaf_params.signed_by(&leaf_key, &issuer).unwrap();

        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![leaf.der().clone(), root.der().clone()],
                    rustls::pki_types::PrivatePkcs8KeyDer::from(leaf_key.serialize_der()).into(),
                )
                .unwrap(),
        );

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut tcp) = stream else { continue };
                let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                if read_http_head(&mut tcp).is_none()
                    || tcp
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .is_err()
                {
                    continue;
                }
                let conn = rustls::ServerConnection::new(Arc::clone(&config)).unwrap();
                let mut tls = rustls::StreamOwned::new(conn, tcp);
                // A client that rejects the certificate aborts the handshake, so this read fails.
                let Some(head) = read_http_head(&mut tls) else {
                    continue;
                };
                // Read the body too: closing with it unread can reset the connection before the
                // client sees the response.
                let length = head
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                if tls.read_exact(&mut body).is_err() {
                    continue;
                }
                let request = ProxiedRequest {
                    line: head.lines().next().unwrap_or_default().to_string(),
                    body: String::from_utf8_lossy(&body).into_owned(),
                };
                let response = reply(&request);
                seen.lock().unwrap().push(request);
                let _ = tls.write_all(response.as_bytes());
                tls.conn.send_close_notify();
                let _ = tls.flush();
            }
        });

        Self {
            url,
            root_pem: root.pem(),
            requests,
        }
    }

    /// The request lines that reached the proxy inside TLS.
    fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .map(|request| request.line.clone())
            .collect()
    }

    /// The requests that reached the proxy inside TLS, with their bodies.
    fn proxied(&self) -> Vec<ProxiedRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// `teams user me` sent through this proxy, with no trust configured beyond the machine's.
    fn user_me(&self) -> Command {
        let mut cmd = self.teams();
        cmd.args(["user", "me", "--retry", "0", "--output", "json"]);
        cmd
    }

    /// `teams` with a token, sent through this proxy, with no trust configured beyond the
    /// machine's.
    fn teams(&self) -> Command {
        let mut cmd = teams();
        cmd.env("TEAMS_CLI_ACCESS_TOKEN", "not-a-real-token")
            .env("HTTPS_PROXY", &self.url)
            .env("https_proxy", &self.url)
            .env_remove("ALL_PROXY")
            .env_remove("all_proxy")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .env_remove("SSL_CERT_FILE")
            .env_remove("SSL_CERT_DIR");
        cmd
    }
}

/// Read up to and including the blank line that ends an HTTP head, one byte at a time so that
/// nothing after it (the TLS handshake, after a `CONNECT`) is consumed.
fn read_http_head(stream: &mut impl Read) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 64 * 1024 || stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    String::from_utf8(head).ok()
}

/// Behind a proxy that inspects TLS, the CLI has to trust the root the user's machine trusts, not
/// only the public roots compiled into it, or every request fails at the handshake.
/// `SSL_CERT_FILE` is read in place of the operating system's store, so the test needs no change
/// to the machine's trust settings.
#[test]
fn a_root_trusted_through_ssl_cert_file_gets_requests_through_an_inspecting_proxy() {
    let proxy = InspectingProxy::start();
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();

    proxy
        .user_me()
        .env("SSL_CERT_FILE", &bundle)
        .assert()
        .code(3)
        .stdout(predicate::str::contains("AUTH_FAILED"));
    assert_eq!(proxy.requests(), ["GET /v1.0/me HTTP/1.1"]);
}

/// Without that root the handshake has to fail, and the error has to say why. reqwest's own text
/// names only the URL; the certificate problem is further down the cause chain. What the verifier
/// says after `invalid peer certificate:` differs by operating system (`UnknownIssuer` on Linux
/// and Windows, the Security framework's description on macOS).
#[test]
fn an_untrusted_inspecting_proxy_fails_with_the_certificate_problem_named() {
    let proxy = InspectingProxy::start();

    proxy.user_me().assert().code(7).stdout(
        predicate::str::contains("NETWORK_ERROR")
            .and(predicate::str::contains("invalid peer certificate"))
            .and(predicate::str::contains("SSL_CERT_FILE")),
    );
    assert!(proxy.requests().is_empty(), "{:?}", proxy.requests());
}

/// A certificate bundle with nothing usable in it makes building the HTTP client fail. The
/// sign-in flows used to panic on that (`Client::new()`); it is a configuration error for every
/// command, reported before anything is sent.
#[test]
fn an_unusable_ssl_cert_file_is_a_config_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("broken.pem");
    fs::write(
        &bundle,
        "-----BEGIN CERTIFICATE-----\nbm90IGEgY2VydGlmaWNhdGU=\n-----END CERTIFICATE-----\n",
    )
    .unwrap();

    for args in [
        &["user", "me", "--retry", "0"][..],
        &[
            "auth",
            "login",
            "--device-code",
            "--client-id",
            "00000000-0000-0000-0000-000000000001",
            "--tenant-id",
            "00000000-0000-0000-0000-000000000002",
        ][..],
    ] {
        teams()
            .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-real-token")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("https_proxy", "http://127.0.0.1:9")
            .env("SSL_CERT_FILE", &bundle)
            .env_remove("SSL_CERT_DIR")
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(10)
            .stdout(
                predicate::str::contains("CONFIG_ERROR")
                    .and(predicate::str::contains("could not set up HTTPS"))
                    .and(predicate::str::contains(
                        "SSL_CERT_FILE / SSL_CERT_DIR name 1",
                    )),
            )
            .stderr(predicate::str::contains("panicked").not());
    }
}

/// A static Linux binary runs where the system has no CA bundle (a `scratch` container), and the
/// Linux verifier refuses to build a client without any root. Mozilla's roots, merged on Linux,
/// keep it building: the command has to get as far as the network (exit 7, the proxy refuses the
/// connection), not stop at the client (exit 10). An empty `SSL_CERT_DIR` and a missing
/// `SSL_CERT_FILE` replace the system bundle, so this holds on any Linux machine.
#[cfg(target_os = "linux")]
#[test]
fn a_linux_machine_without_a_ca_bundle_still_builds_a_client() {
    let dir = tempfile::tempdir().unwrap();

    teams()
        .env("TEAMS_CLI_ACCESS_TOKEN", "not-a-real-token")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env("SSL_CERT_FILE", dir.path().join("missing.pem"))
        .env("SSL_CERT_DIR", dir.path())
        .args(["user", "me", "--retry", "0", "--output", "json"])
        .assert()
        .code(7)
        .stdout(predicate::str::contains("NETWORK_ERROR"));
}

/// `--history` is checked by clap, so a value that is not `all`, `none` or an
/// RFC 3339 timestamp is a usage error before any credentials are needed.
#[test]
fn chat_members_add_rejects_a_history_value_that_is_not_rfc3339() {
    teams()
        .args([
            "chat",
            "members",
            "add",
            "19:abc@thread.v2",
            "--user-id",
            "user-id",
            "--history",
            "2026-11-01",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("RFC 3339"));
}

/// The README forms of `--history` parse; they then stop at authentication.
#[test]
fn chat_members_add_documented_history_forms_parse() {
    for value in ["all", "none", "2026-11-01T00:00:00Z"] {
        teams()
            .args([
                "chat",
                "members",
                "add",
                "19:abc@thread.v2",
                "--user-id",
                "user-id",
                "--history",
                value,
                "--output",
                "json",
            ])
            .assert()
            .code(3);
    }
}

/// Graph answers a chat member add with `201 Created`, a `Location` header and no body, as
/// Microsoft documents it. The CLI used to report the empty body as a parse failure after the
/// member had been added, which invites a repeat add. It now reads the member back from the
/// location, through the binary and the real request path.
#[test]
fn chat_members_add_reads_the_member_back_after_an_empty_201() {
    let proxy = InspectingProxy::answering(|request| {
        if request.line.starts_with("POST ") {
            http_reply(
                "201 Created",
                &[(
                    "Location",
                    "/chats/19:abc@thread.v2/members/MCMjMjQzMmI1N2I=",
                )],
                "",
            )
        } else {
            http_reply(
                "200 OK",
                &[("Content-Type", "application/json")],
                r#"{"id":"MCMjMjQzMmI1N2I=","displayName":"Alice","roles":[],"visibleHistoryStartDateTime":"0001-01-01T00:00:00Z"}"#,
            )
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();

    let output = proxy
        .teams()
        .env("SSL_CERT_FILE", &bundle)
        .args([
            "chat",
            "members",
            "add",
            "19:abc@thread.v2",
            "--user-id",
            "user-id",
            "--history",
            "all",
            "--retry",
            "0",
            "--output",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["data"]["id"], "MCMjMjQzMmI1N2I=");
    assert_eq!(envelope["data"]["displayName"], "Alice");
    assert_eq!(
        envelope["data"]["visibleHistoryStartDateTime"],
        "0001-01-01T00:00:00Z"
    );

    let proxied = proxy.proxied();
    let lines: Vec<&str> = proxied.iter().map(|r| r.line.as_str()).collect();
    assert_eq!(
        lines,
        [
            "POST /v1.0/chats/19:abc@thread.v2/members HTTP/1.1",
            "GET /v1.0/chats/19:abc@thread.v2/members/MCMjMjQzMmI1N2I= HTTP/1.1",
        ]
    );
    let sent: serde_json::Value = serde_json::from_str(&proxied[0].body).unwrap();
    assert_eq!(sent["visibleHistoryStartDateTime"], "0001-01-01T00:00:00Z");
}

/// When the read-back fails, the add has still happened: the command warns, prints the
/// membership ID from `Location` and exits 0, so nobody re-runs it.
#[test]
fn chat_members_add_keeps_the_location_id_when_the_read_back_fails() {
    let proxy = InspectingProxy::answering(|request| {
        if request.line.starts_with("POST ") {
            http_reply(
                "201 Created",
                &[("Location", "/chats/19:abc@thread.v2/members/member-id")],
                "",
            )
        } else {
            http_reply(
                "403 Forbidden",
                &[("Content-Type", "application/json")],
                r#"{"error":{"code":"Forbidden","message":"Missing scope."}}"#,
            )
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();

    proxy
        .teams()
        .env("SSL_CERT_FILE", &bundle)
        .args([
            "chat",
            "members",
            "add",
            "19:abc@thread.v2",
            "--user-id",
            "user-id",
            "--retry",
            "0",
            "--output",
            "json",
        ])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(r#""id": "member-id""#))
        .stderr(predicate::str::contains("reading it back failed"));
    let proxied = proxy.proxied();
    assert_eq!(proxied.len(), 2, "{proxied:?}");
    let sent: serde_json::Value = serde_json::from_str(&proxied[0].body).unwrap();
    assert!(sent.get("visibleHistoryStartDateTime").is_none(), "{sent}");
}

/// A token that reads as delegated, issued to `application-id`, with `Presence.ReadWrite`. It
/// is never verified: the tests below send it only to a closed port or to `InspectingProxy`.
fn presence_test_token() -> String {
    let payload = serde_json::json!({ "azp": "application-id", "scp": "Presence.ReadWrite" });
    format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(payload.to_string())
    )
}

/// `teams` with [`presence_test_token`] and its own home, sent to a closed local port, so any
/// request fails at once and none leaves the host.
#[cfg(not(windows))]
fn presence_hold_teams(home: &std::path::Path) -> Command {
    let mut cmd = teams();
    cmd.env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("TEAMS_CLI_ACCESS_TOKEN", presence_test_token())
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy");
    cmd
}

/// Every file under `dir`.
#[cfg(not(windows))]
fn files_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// Holding presence is off unless asked for. When `TEAMS_CLI_HOLD_PRESENCE` asks, a Graph
/// command first tries to hold the user's presence Available, and a failed write only warns: the
/// command still ends with its own outcome. The attempt is recorded, so a second command inside
/// the refresh interval sends nothing, and `--hold-presence=false` beats the variable.
/// Not on Windows, whose config directory ignores `HOME`.
#[cfg(not(windows))]
#[test]
fn presence_hold_is_off_by_default_and_warns_once_when_asked_for() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let run = |extra: &[&str], hold: Option<&str>| {
        let mut cmd = presence_hold_teams(home.path());
        if let Some(hold) = hold {
            cmd.env("TEAMS_CLI_HOLD_PRESENCE", hold);
        }
        cmd.args(["user", "me", "--retry", "0", "--output", "json"])
            .args(extra)
            .assert()
            .code(7)
    };
    let warning = "Could not set presence to Available";

    run(&[], None).stderr(predicate::str::contains(warning).not());
    run(&[], Some("0")).stderr(predicate::str::contains(warning).not());
    run(&["--hold-presence=false"], Some("1")).stderr(predicate::str::contains(warning).not());
    assert!(
        !files_under(home.path())
            .iter()
            .any(|p| p.to_string_lossy().contains("presence")),
        "nothing about presence is written while it is off"
    );

    run(&[], Some("1")).stderr(predicate::str::contains(warning));
    run(&[], Some("1")).stderr(predicate::str::contains(warning).not());

    let state = files_under(home.path())
        .into_iter()
        .find(|p| p.ends_with("presence/profile-default.json"))
        .expect("presence state file");
    let state: serde_json::Value = serde_json::from_slice(&fs::read(state).unwrap()).unwrap();
    assert!(state["attempted_at"].is_string());
}

/// A profile's `hold_presence = true` turns it on for that profile only, so a bot account can
/// hold presence while the person's own profile never does.
#[cfg(not(windows))]
#[test]
fn presence_hold_follows_the_profiles_setting() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config = home.path().join("config.toml");
    fs::write(
        &config,
        "[profiles.bot]\nhold_presence = true\n\n[profiles.me]\nauth_flow = \"device-code\"\n",
    )
    .unwrap();
    let run = |profile: &str, extra: &[&str]| {
        presence_hold_teams(home.path())
            .args(["--config", config.to_str().unwrap(), "--profile", profile])
            .args(["user", "me", "--retry", "0", "--output", "json"])
            .args(extra)
            .assert()
            .code(7)
    };
    let warning = "Could not set presence to Available";

    run("me", &[]).stderr(predicate::str::contains(warning).not());
    run("bot", &["--hold-presence=false"]).stderr(predicate::str::contains(warning).not());
    run("bot", &[]).stderr(predicate::str::contains(warning));
}

/// A usage error abandons the presence write, and the command that follows it
/// tries again at once rather than waiting out the refresh interval.
#[cfg(not(windows))]
#[test]
fn presence_hold_retries_after_a_usage_error() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let run = |args: &[&str]| {
        presence_hold_teams(home.path())
            .env("TEAMS_CLI_HOLD_PRESENCE", "1")
            .args(args)
            .args(["--retry", "0", "--output", "json"])
            .assert()
    };

    run(&["message", "list"]).code(2);
    run(&["user", "me"])
        .code(7)
        .stderr(predicate::str::contains(
            "Could not set presence to Available",
        ));
}

/// Graph standing in for the presence tests: `setPresence` succeeds and `/me` returns a user.
fn presence_graph() -> InspectingProxy {
    InspectingProxy::answering(|request| {
        if request.line.starts_with("POST ") {
            http_reply("200 OK", &[], "")
        } else {
            http_reply(
                "200 OK",
                &[("Content-Type", "application/json")],
                r#"{"id":"user-id","displayName":"Bot","userPrincipalName":"bot@example.com"}"#,
            )
        }
    })
}

/// Without being asked, a command sends only its own request: no presence write reaches Graph.
#[test]
fn a_command_sends_no_presence_write_by_default() {
    let proxy = presence_graph();
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();

    proxy
        .teams()
        .env("SSL_CERT_FILE", &bundle)
        .env("TEAMS_CLI_ACCESS_TOKEN", presence_test_token())
        .args(["user", "me", "--retry", "0", "--output", "json"])
        .assert()
        .success();
    assert_eq!(proxy.requests(), ["GET /v1.0/me HTTP/1.1"]);
}

/// Asked to, the command also sends the documented `setPresence`: this application's ID as the
/// session, Available/Available, expiring after an hour. Not on Windows, whose config directory
/// ignores `HOME`, so the refresh interval would carry over between runs.
#[cfg(not(windows))]
#[test]
fn a_command_holds_presence_through_set_presence_when_asked() {
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let proxy = presence_graph();
    let bundle = home.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();

    proxy
        .teams()
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("SSL_CERT_FILE", &bundle)
        .env("TEAMS_CLI_ACCESS_TOKEN", presence_test_token())
        .args([
            "--hold-presence",
            "user",
            "me",
            "--retry",
            "0",
            "--output",
            "json",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("Could not set presence").not());

    let mut proxied = proxy.proxied();
    proxied.sort_by(|a, b| a.line.cmp(&b.line));
    let lines: Vec<&str> = proxied.iter().map(|r| r.line.as_str()).collect();
    assert_eq!(
        lines,
        [
            "GET /v1.0/me HTTP/1.1",
            "POST /v1.0/me/presence/setPresence HTTP/1.1",
        ]
    );
    let sent: serde_json::Value = serde_json::from_str(&proxied[1].body).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({
            "sessionId": "application-id",
            "availability": "Available",
            "activity": "Available",
            "expirationDuration": "PT1H"
        })
    );
}

#[test]
fn calendar_help_lists_the_read_only_commands() {
    teams()
        .args(["calendar", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("list")
                .and(predicate::str::contains("get"))
                .and(predicate::str::contains("free"))
                .and(predicate::str::contains("busy")),
        );
}

/// The scope is not in the default login scopes, so `--help` has to say which one is needed.
#[test]
fn calendar_list_help_names_the_flags_and_the_scope() {
    teams()
        .args(["calendar", "list", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("--from <FROM>")
                .and(predicate::str::contains("--to <TO>"))
                .and(predicate::str::contains("--tz <IANA_NAME>"))
                .and(predicate::str::contains("--response <RESPONSE>"))
                .and(predicate::str::contains("--show-as <SHOW_AS>"))
                .and(predicate::str::contains("--include-cancelled"))
                .and(predicate::str::contains("workingElsewhere"))
                .and(predicate::str::contains("Calendars.Read")),
        );
}

#[test]
fn help_json_includes_the_calendar_commands() {
    let result = teams().arg("--help-json").assert().success();
    let help: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    let calendar = help["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "calendar")
        .unwrap();
    let subcommands = calendar["subcommands"].as_array().unwrap();
    let names: Vec<&str> = subcommands
        .iter()
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["list", "get", "free", "busy"]);

    let flags = |name: &str| -> Vec<String> {
        subcommands
            .iter()
            .find(|command| command["name"] == name)
            .unwrap()["flags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|flag| flag["name"].as_str().unwrap().to_string())
            .collect()
    };
    for flag in [
        "--from",
        "--to",
        "--tz",
        "--response",
        "--show-as",
        "--include-cancelled",
    ] {
        assert!(flags("list").iter().any(|name| name == flag), "list {flag}");
    }
    for flag in ["--from", "--to", "--tz", "--duration", "--ignore-tentative"] {
        assert!(flags("free").iter().any(|name| name == flag), "free {flag}");
    }
    assert!(flags("busy")
        .iter()
        .any(|name| name == "--ignore-tentative"));
    assert!(flags("get").iter().any(|name| name == "--tz"));
}

/// Times and zone names are checked before a token is resolved, so a mistyped one is a usage
/// error (exit code 2) and not an authentication failure (3). Piped stdout is JSON, so the
/// message is in the error envelope there.
#[test]
fn calendar_rejects_bad_times_and_zones_before_it_needs_credentials() {
    teams()
        .args(["calendar", "list", "--tz", "GMT Standard Time"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("IANA time zone name"));

    teams()
        .args(["calendar", "get", "event-id", "--tz", "Mars/Olympus"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("IANA time zone name"));

    teams()
        .args(["calendar", "list", "--from", "tomorrow", "--tz", "UTC"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("ISO 8601"));

    for command in ["list", "busy"] {
        teams()
            .args([
                "calendar",
                command,
                "--from",
                "2026-01-15T17:00:00Z",
                "--to",
                "2026-01-15T09:00:00Z",
            ])
            .assert()
            .code(2)
            .stdout(predicate::str::contains("--to").and(predicate::str::contains("after")));
    }

    // 01:30 does not exist in London on the night the clocks go forward.
    teams()
        .args([
            "calendar",
            "free",
            "--from",
            "2027-03-28T01:30",
            "--tz",
            "Europe/London",
            "--duration",
            "30",
        ])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("clocks skip"));
}

#[test]
fn calendar_usage_errors_keep_the_json_envelope() {
    let result = teams()
        .args(["calendar", "list", "--tz", "Nowhere", "--output", "json"])
        .assert()
        .code(2);
    let envelope: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(envelope["success"], false);
    assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
}

#[test]
fn calendar_list_rejects_unknown_filter_values() {
    teams()
        .args(["calendar", "list", "--response", "maybe"])
        .assert()
        .code(2)
        .stderr(
            predicate::str::contains("accepted")
                .and(predicate::str::contains("tentative"))
                .and(predicate::str::contains("organizer"))
                .and(predicate::str::contains("declined")),
        );

    teams()
        .args(["calendar", "list", "--show-as", "away"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("workingElsewhere").and(predicate::str::contains("oof")));
}

#[test]
fn calendar_free_needs_a_positive_duration() {
    teams()
        .args(["calendar", "free", "--tz", "UTC"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--duration <MINUTES>"));

    for duration in ["0", "-15", "half"] {
        teams()
            .args(["calendar", "free", "--duration", duration])
            .assert()
            .code(2);
    }
}

/// The documented forms parse; they then stop at authentication (exit code 3).
#[test]
fn documented_calendar_commands_parse_before_authentication() {
    let commands: [&[&str]; 8] = [
        &["calendar", "list"],
        &[
            "calendar",
            "list",
            "--from",
            "2026-01-15T09:00:00Z",
            "--to",
            "2026-01-15T17:30:00Z",
            "--tz",
            "Europe/London",
        ],
        &[
            "calendar",
            "list",
            "--from",
            "2026-01-15",
            "--to",
            "2026-01-17",
            "--tz",
            "Europe/London",
            "--response",
            "accepted",
            "--response",
            "organizer",
            "--show-as",
            "busy",
            "--show-as",
            "oof",
            "--show-as",
            "workingElsewhere",
            "--include-cancelled",
            "--all-pages",
        ],
        &["calendar", "get", "AAMkAGI2=", "--tz", "Europe/London"],
        &[
            "calendar",
            "free",
            "--from",
            "2026-01-15T09:00",
            "--to",
            "2026-01-15T17:30",
            "--tz",
            "Europe/London",
            "--duration",
            "30",
        ],
        &[
            "calendar",
            "free",
            "--duration",
            "60",
            "--ignore-tentative",
            "--tz",
            "UTC",
        ],
        &[
            "calendar",
            "busy",
            "--from",
            "2026-01-15T09:00:00+01:00",
            "--to",
            "2026-01-15T17:30:00+01:00",
        ],
        &["calendar", "busy", "--ignore-tentative", "--tz", "UTC"],
    ];
    for args in commands {
        teams()
            .args(args)
            .args(["--output", "json"])
            .assert()
            .code(3);
    }
}

/// Graph takes no such year, and a day more has to fit on either side.
#[test]
fn calendar_rejects_a_year_out_of_range_before_auth() {
    for command in [
        &["calendar", "list"][..],
        &["calendar", "busy"],
        &["calendar", "free", "--duration", "30"],
    ] {
        for from in ["9999-12-31", "0001-01-01T00:00:00Z"] {
            teams()
                .args(command)
                .args(["--from", from, "--tz", "UTC", "--output", "json"])
                .assert()
                .code(2)
                .stdout(predicate::str::contains("INVALID_INPUT"))
                .stdout(predicate::str::contains("out of range"));
        }
    }
}

/// An empty ID, as from an unset shell variable, would read the whole events collection, and a
/// dot segment another resource.
#[test]
fn calendar_get_rejects_an_id_that_names_no_event_before_auth() {
    for id in ["", "  ", ".", ".."] {
        teams()
            .args(["calendar", "get", id, "--tz", "UTC", "--output", "json"])
            .assert()
            .code(2)
            .stdout(predicate::str::contains("INVALID_INPUT"));
    }
}

/// Runs `teams calendar ...` against a Graph that answers each request line with the status and
/// body `reply` gives, and returns what it printed and the request lines Graph saw.
fn calendar_against_graph(
    reply: impl Fn(&str) -> (&'static str, serde_json::Value) + Send + 'static,
    args: &[&str],
) -> (std::process::Output, Vec<String>) {
    calendar_against_graph_with_env(reply, args, &[])
}

fn calendar_against_graph_with_env(
    reply: impl Fn(&str) -> (&'static str, serde_json::Value) + Send + 'static,
    args: &[&str],
    env: &[(&str, &str)],
) -> (std::process::Output, Vec<String>) {
    let proxy = InspectingProxy::answering(move |request| {
        let (status, body) = reply(&request.line);
        http_reply(
            status,
            &[("Content-Type", "application/json")],
            &body.to_string(),
        )
    });
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("proxy-root.pem");
    fs::write(&bundle, &proxy.root_pem).unwrap();
    let output = proxy
        .teams()
        .env("SSL_CERT_FILE", &bundle)
        .envs(env.iter().copied())
        .arg("calendar")
        .args(args)
        .args(["--retry", "0"])
        .output()
        .unwrap();
    let lines = proxy.proxied().into_iter().map(|r| r.line).collect();
    (output, lines)
}

/// Leave on 22 December, a meeting at 23:00 UTC the evening before, and one a day later.
fn leave_and_meetings() -> serde_json::Value {
    let event = |id: &str, start: &str, end: &str, all_day: bool| {
        serde_json::json!({
            "id": id,
            "subject": id,
            "start": { "dateTime": format!("{start}.0000000"), "timeZone": "UTC" },
            "end": { "dateTime": format!("{end}.0000000"), "timeZone": "UTC" },
            "isAllDay": all_day,
            "showAs": "busy",
            "isOrganizer": true,
        })
    };
    serde_json::json!({ "value": [
        event("Early", "2026-12-21T23:00:00", "2026-12-21T23:30:00", false),
        event("Leave", "2026-12-22T00:00:00", "2026-12-23T00:00:00", true),
        event("Later", "2026-12-23T12:00:00", "2026-12-23T13:00:00", false),
    ]})
}

/// Graph keeps all-day events on UTC days. On the evening of the 22nd in New York, already the
/// 23rd in UTC, every command has to ask from the 22nd to be told of leave that day.
#[test]
fn calendar_commands_see_all_day_leave_after_midnight_utc() {
    let range = [
        "--from",
        "2026-12-22T20:00",
        "--to",
        "2026-12-22T22:00",
        "--tz",
        "America/New_York",
        "--output",
        "json",
    ];
    for command in [&["list"][..], &["busy"], &["free", "--duration", "30"]] {
        let args = [command, &range[..]].concat();
        let (output, lines) = calendar_against_graph(|_| ("200 OK", leave_and_meetings()), &args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("startDateTime=2026-12-22T23%3A59%3A59Z"),
            "{lines:?}"
        );
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let data = envelope["data"].as_array().unwrap();
        match command[0] {
            "list" => {
                assert_eq!(data.len(), 1, "{data:?}");
                assert_eq!(data[0]["subject"], "Leave");
                assert_eq!(data[0]["start"]["dateTime"], "2026-12-22T00:00:00.0000000");
                assert_eq!(data[0]["start"]["timeZone"], "America/New_York");
            }
            "busy" => assert_eq!(data[0]["durationMinutes"], 120),
            _ => assert!(data.is_empty(), "{data:?}"),
        }
    }
}

/// Graph sorts by UTC, where the 08:00 meeting in Tokyo comes before the all-day event.
#[test]
fn calendar_list_orders_and_prints_events_in_the_readers_zone() {
    let args = |format| {
        [
            "list",
            "--from",
            "2026-12-22",
            "--tz",
            "Asia/Tokyo",
            "--output",
            format,
        ]
    };
    let (output, _) = calendar_against_graph(|_| ("200 OK", leave_and_meetings()), &args("human"));
    let table = String::from_utf8(output.stdout).unwrap();
    let leave = table.find("Leave").expect(&table);
    let early = table.find("2026-12-22 08:00 +09:00").expect(&table);
    assert!(leave < early, "{table}");
    assert!(!table.contains("Later"), "{table}");

    let (output, _) = calendar_against_graph(|_| ("200 OK", leave_and_meetings()), &args("json"));
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["data"][0]["subject"], "Leave");
    assert_eq!(
        envelope["data"][1]["start"],
        serde_json::json!({ "dateTime": "2026-12-22T08:00:00.0000000", "timeZone": "Asia/Tokyo" })
    );
}

/// A login would not help while `TEAMS_CLI_ACCESS_TOKEN` is set: that token is used first.
#[test]
fn calendar_403_with_a_token_from_the_environment_says_to_replace_it() {
    let body = serde_json::json!({ "error": { "code": "ErrorAccessDenied", "message": "No." } });
    let args = ["list", "--tz", "UTC", "--output", "json"];
    let (output, _) = calendar_against_graph(move |_| ("403 Forbidden", body.clone()), &args);
    assert_eq!(output.status.code(), Some(4));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("TEAMS_CLI_ACCESS_TOKEN is used ahead"),
        "{text}"
    );
    // Its scopes are not the saved login's, so a command built from them could drop some.
    assert!(!text.contains("auth login --scopes"), "{text}");
}

/// Graph refuses `/me` to an app-only token with a general error, so the CLI says why first.
#[test]
fn calendar_rejects_app_only_auth_before_graph() {
    let payload = serde_json::json!({ "roles": ["Calendars.Read"] });
    let token = format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(payload.to_string())
    );
    let env = [("TEAMS_CLI_ACCESS_TOKEN", token.as_str())];
    let args = ["list", "--tz", "UTC", "--output", "json"];
    let (output, requests) =
        calendar_against_graph_with_env(|_| ("200 OK", leave_and_meetings()), &args, &env);
    assert_eq!(output.status.code(), Some(4));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("requires delegated Microsoft Graph auth"),
        "{text}"
    );
    // A login changes nothing while the variable is set, and the default one lacks the scope.
    assert!(text.contains("unset TEAMS_CLI_ACCESS_TOKEN"), "{text}");
    assert!(text.contains("Calendars.Read"), "{text}");
    assert!(requests.is_empty(), "{requests:?}");
}

/// Graph's first page holds only the 08:00 meeting; the all-day event that starts the reader's day
/// comes on the second. A small `--page-size` must not hide it.
#[test]
fn calendar_list_reads_past_the_first_page_without_all_pages() {
    let reply = |line: &str| {
        let events = leave_and_meetings()["value"].clone();
        let body = if line.contains("skip=1") {
            serde_json::json!({ "value": [events[1]] })
        } else {
            serde_json::json!({
                "value": [events[0]],
                "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/calendarView?$skip=1",
            })
        };
        ("200 OK", body)
    };
    let args = [
        "list",
        "--from",
        "2026-12-22",
        "--tz",
        "Asia/Tokyo",
        "--page-size",
        "1",
        "--output",
        "json",
    ];
    let (output, lines) = calendar_against_graph(reply, &args);
    assert_eq!(lines.len(), 2, "{lines:?}");
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let subjects: Vec<_> = envelope["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["subject"].as_str().unwrap())
        .collect();
    assert_eq!(subjects, ["Leave", "Early"]);
    assert_eq!(envelope["metadata"]["has_more"], false);
}

#[test]
fn calendar_get_and_plain_list_give_times_in_the_readers_zone() {
    let early = |_: &str| ("200 OK", leave_and_meetings()["value"][0].clone());
    let args = ["get", "Early", "--tz", "Asia/Tokyo", "--output", "json"];
    let (output, _) = calendar_against_graph(early, &args);
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        envelope["data"]["start"],
        serde_json::json!({ "dateTime": "2026-12-22T08:00:00.0000000", "timeZone": "Asia/Tokyo" })
    );

    let args = [
        "list",
        "--from",
        "2026-12-22",
        "--tz",
        "Asia/Tokyo",
        "--output",
        "plain",
    ];
    let (output, _) = calendar_against_graph(|_| ("200 OK", leave_and_meetings()), &args);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("2026-12-22T08:00:00.0000000"), "{text}");
    assert!(!text.contains("2026-12-21T23:00"), "{text}");
}

/// A POSIX rule gives an offset but no name to print, and UTC may not be what the user meant.
#[cfg(unix)]
#[test]
fn calendar_falls_back_to_utc_with_a_warning_when_the_system_zone_has_no_name() {
    let run = |tz: &'static [&'static str]| {
        let args = [&["list", "--from", "2026-07-01", "--output", "json"], tz].concat();
        let reply = |_: &str| ("200 OK", serde_json::json!({ "value": [] }));
        let env = [("TZ", "GMT0BST,M3.5.0/1,M10.5.0")];
        let (output, lines) = calendar_against_graph_with_env(reply, &args, &env);
        // The warning must not reach stdout, which is JSON.
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(envelope["success"], true);
        (String::from_utf8(output.stderr).unwrap(), lines)
    };
    let (stderr, lines) = run(&[]);
    assert!(stderr.contains("times are in UTC"), "{stderr}");
    assert!(
        lines[0].contains("startDateTime=2026-07-01T00%3A00%3A00Z"),
        "{lines:?}"
    );
    let (stderr, lines) = run(&["--tz", "Europe/London"]);
    assert!(!stderr.contains("times are in UTC"), "{stderr}");
    assert!(
        lines[0].contains("startDateTime=2026-06-30T23%3A00%3A00Z"),
        "{lines:?}"
    );
}
