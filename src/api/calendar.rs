use jiff::Timestamp;

use crate::config::{ensure_offline_access, DEFAULT_DELEGATED_SCOPES};
use crate::error::{Result, TeamsError};
use crate::models::calendar::Event;

use super::client::{GraphClient, PaginationOpts};
use super::endpoints;

/// What `calendar list`, `free` and `busy` read of each event. Without `$select` Graph sends
/// the whole event, body included.
const LIST_SELECT: &str = "id,subject,start,end,isAllDay,showAs,responseStatus,isCancelled,\
    isOrganizer,isOnlineMeeting,onlineMeeting,organizer,location,type,seriesMasterId,sensitivity,\
    webLink";

/// `calendar get` adds who was invited and the start of the body.
const GET_SELECT: &str = "id,subject,start,end,isAllDay,showAs,responseStatus,isCancelled,\
    isOrganizer,isOnlineMeeting,onlineMeeting,organizer,location,type,seriesMasterId,sensitivity,\
    webLink,bodyPreview,attendees";

/// Page size for reading every event in a range.
const RANGE_PAGE_SIZE: u64 = 200;

/// The delegated scope the calendar commands need. It is not in the default login scopes.
pub const CALENDAR_SCOPE: &str = "Calendars.Read";

/// The scopes that let these commands read the user's calendar in full. `Calendars.ReadBasic`
/// does not: it leaves out fields such as the body preview.
const READS_CALENDAR: &[&str] = &[
    CALENDAR_SCOPE,
    "Calendars.ReadWrite",
    "Calendars.Read.Shared",
    "Calendars.ReadWrite.Shared",
];

/// Every event between `from` and `to`, with recurring series expanded into their occurrences.
/// Times are in UTC, which unlike a wall-clock time in another zone always names one instant.
///
/// Graph matches and sorts an all-day event by its UTC day, not the reader's. Pass the range that
/// [`crate::cli::calendar_slots::fetch_range`] gives. One page of the answer may hold none of the
/// reader's events, or not the earliest, so this always reads them all.
pub async fn list_events(
    client: &GraphClient,
    from: Timestamp,
    to: Timestamp,
) -> Result<Vec<Event>> {
    list_events_at(client, &endpoints::my_calendar_view(), from, to).await
}

pub(crate) async fn list_events_at(
    client: &GraphClient,
    url: &str,
    from: Timestamp,
    to: Timestamp,
) -> Result<Vec<Event>> {
    let (from, to) = (from.to_string(), to.to_string());
    let page = client
        .get_paged(
            url,
            &[
                ("startDateTime", from.as_str()),
                ("endDateTime", to.as_str()),
                ("$select", LIST_SELECT),
                ("$orderby", "start/dateTime"),
            ],
            &PaginationOpts {
                page_size: RANGE_PAGE_SIZE,
                all_pages: true,
            },
        )
        .await
        .map_err(|err| with_calendar_scope_hint(client, err, token_from_env()))?;
    Ok(page.items)
}

/// One event, with its attendees. Times are in UTC.
pub async fn get_event(client: &GraphClient, event_id: &str) -> Result<Event> {
    get_event_at(client, &endpoints::my_event(event_id)).await
}

pub(crate) async fn get_event_at(client: &GraphClient, url: &str) -> Result<Event> {
    client
        .get(url, &[("$select", GET_SELECT)])
        .await
        .map_err(|err| with_calendar_scope_hint(client, err, token_from_env()))
}

/// Whether `TEAMS_CLI_ACCESS_TOKEN` gave the token in use.
fn token_from_env() -> bool {
    std::env::var_os("TEAMS_CLI_ACCESS_TOKEN").is_some()
}

/// Graph refuses `/me` to an app-only token with a general error, so say why before asking it.
pub fn require_signed_in_user(client: &GraphClient) -> Result<()> {
    let app_only = client
        .token
        .unverified_claims()
        .is_some_and(|claims| claims.auth_type() == "app-only");
    if !app_only {
        return Ok(());
    }
    let first = if token_from_env() {
        "unset TEAMS_CLI_ACCESS_TOKEN, which is used ahead of any login, and "
    } else {
        ""
    };
    Err(TeamsError::PermissionDenied(format!(
        "Reading your calendar requires delegated Microsoft Graph auth: an app-only token has no \
         signed-in user.\nHint: {first}sign in as a user with `teams --profile {} auth login \
         --scopes \"{DEFAULT_DELEGATED_SCOPES} {CALENDAR_SCOPE}\"`.",
        client.token.profile
    )))
}

/// Graph answers a calendar read without the scope with 403 `ErrorAccessDenied` and "Access is
/// denied. Check credentials and try again.", which names no permission. The scope is not in the
/// default login scopes, so nearly every first use ends here: say which one and how to get it.
/// A token that already carries a calendar scope was refused for another reason and gets no hint.
fn with_calendar_scope_hint(
    client: &GraphClient,
    err: TeamsError,
    token_from_env: bool,
) -> TeamsError {
    let TeamsError::PermissionDenied(message) = err else {
        return err;
    };
    let claims = client.token.unverified_claims();
    let granted = claims
        .as_ref()
        .and_then(|claims| claims.scp.as_deref())
        // A token the CLI cannot read still came with a list of what it was granted.
        .or(client.token.scope.as_deref())
        .unwrap_or_default()
        .trim();
    if granted
        .split_whitespace()
        .any(|scope| READS_CALENDAR.iter().any(|s| s.eq_ignore_ascii_case(scope)))
    {
        return TeamsError::PermissionDenied(message);
    }
    let remedy = if token_from_env {
        // That token's scopes say nothing of what the saved login has, so give no login command.
        "the token in TEAMS_CLI_ACCESS_TOKEN is used ahead of any login, so replace it with one \
         that has the permission, or unset it to use your saved login"
            .to_string()
    } else {
        // A login replaces the profile's token, so ask again for what this one has.
        let (scopes, others) = if granted.is_empty() {
            (
                DEFAULT_DELEGATED_SCOPES.to_string(),
                ". What this login has now is not known, so add any other scopes you use",
            )
        } else {
            (ensure_offline_access(granted), "")
        };
        format!(
            "it is not in the default login scopes, so sign in again and ask for it: \
             `teams --profile {} auth login --scopes \"{scopes} {CALENDAR_SCOPE}\"` (add \
             `--device-code` on a machine with no browser, and the same `--config` if you gave one){others}",
            client.token.profile
        )
    };
    // The client's own hint for a 403 is general; this one replaces it.
    let message = message
        .split_once("\nHint: ")
        .map_or(message.as_str(), |(error, _)| error);
    TeamsError::PermissionDenied(format!(
        "{message}\nHint: calendar commands need the delegated Microsoft Graph permission \
         {CALENDAR_SCOPE}; {remedy}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::token::TokenInfo;
    use crate::config::NetworkConfig;
    use reqwest::Client;
    use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client_with_token(access_token: &str) -> GraphClient {
        GraphClient {
            http: Client::new(),
            token: TokenInfo {
                access_token: access_token.into(),
                expires_at: None,
                token_type: "Bearer".into(),
                scope: None,
                refresh_token: None,
                profile: "default".into(),
            },
            network: NetworkConfig {
                timeout: 30,
                max_retries: 0,
                retry_backoff_base: 2,
            },
        }
    }

    fn test_client() -> GraphClient {
        client_with_token("test-token")
    }

    fn jwt_with(claims: serde_json::Value) -> String {
        use base64::Engine;
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string());
        format!("header.{payload}.signature")
    }

    fn utc(value: &str) -> Timestamp {
        value.parse().unwrap()
    }

    fn range() -> (Timestamp, Timestamp) {
        (utc("2026-12-22T09:00:00Z"), utc("2026-12-22T17:00:00Z"))
    }

    fn graph_event(id: &str, start: &str, end: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "subject": id,
            "start": { "dateTime": format!("{start}.0000000"), "timeZone": "UTC" },
            "end": { "dateTime": format!("{end}.0000000"), "timeZone": "UTC" },
            "isAllDay": false,
            "showAs": "busy",
            "responseStatus": { "response": "accepted", "time": "0001-01-01T00:00:00Z" },
            "isCancelled": false,
            "isOnlineMeeting": false,
            "onlineMeeting": null,
        })
    }

    #[tokio::test]
    async fn list_asks_calendar_view_for_the_range() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/calendarView"))
            .and(query_param("startDateTime", "2026-12-22T09:00:00Z"))
            .and(query_param("endDateTime", "2026-12-22T17:00:00Z"))
            .and(query_param("$orderby", "start/dateTime"))
            .and(query_param("$select", LIST_SELECT))
            .and(query_param("$top", "200"))
            .and(header("Authorization", "Bearer test-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [graph_event("standup", "2026-12-22T09:00:00", "2026-12-22T09:15:00")]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let (from, to) = range();
        let events = list_events_at(
            &test_client(),
            &endpoints::my_calendar_view_at(&server.uri()),
            from,
            to,
        )
        .await
        .unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].subject.as_deref(), Some("standup"));
        assert_eq!(events[0].response(), "accepted");
    }

    #[tokio::test]
    async fn a_range_is_read_to_its_last_page() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/calendarView"))
            .and(query_param("$top", "200"))
            .and(query_param_is_missing("$skip"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [graph_event("a", "2026-12-22T10:00:00", "2026-12-22T11:00:00")],
                "@odata.nextLink": format!("{}/me/calendarView?$skip=200", server.uri())
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/me/calendarView"))
            .and(query_param("$skip", "200"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [graph_event("b", "2026-12-22T14:00:00", "2026-12-22T15:00:00")]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let (from, to) = range();
        let events = list_events_at(
            &test_client(),
            &endpoints::my_calendar_view_at(&server.uri()),
            from,
            to,
        )
        .await
        .unwrap();

        assert_eq!(events.len(), 2);

        // The same events through the arithmetic `calendar free` runs.
        let tz = &jiff::tz::TimeZone::UTC;
        let busy = crate::cli::calendar_slots::busy(&events, from, to, tz, false).unwrap();
        let gaps =
            crate::cli::calendar_slots::free(&busy, from, to, jiff::SignedDuration::from_mins(60));
        assert_eq!(
            gaps,
            [
                (from, utc("2026-12-22T10:00:00Z")),
                (utc("2026-12-22T11:00:00Z"), utc("2026-12-22T14:00:00Z")),
                (utc("2026-12-22T15:00:00Z"), to),
            ]
        );
    }

    /// Event IDs are base64 with `/`, `+` and `=`; unencoded, a `/` would name another resource.
    #[tokio::test]
    async fn get_reads_one_event_with_attendees() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/events/AAMk%2Fab%2Bc%3D"))
            .and(query_param("$select", GET_SELECT))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "AAMk/ab+c=",
                "subject": "Release review",
                "start": { "dateTime": "2026-12-22T14:00:00.0000000", "timeZone": "Europe/London" },
                "end": { "dateTime": "2026-12-22T15:00:00.0000000", "timeZone": "Europe/London" },
                "responseStatus": { "response": "organizer", "time": "0001-01-01T00:00:00Z" },
                "attendees": [
                    {
                        "type": "required",
                        "status": { "response": "accepted", "time": "2026-12-20T10:00:00Z" },
                        "emailAddress": { "name": "Ada", "address": "ada@example.com" }
                    },
                    {
                        "type": "optional",
                        "status": { "response": "none", "time": "0001-01-01T00:00:00Z" },
                        "emailAddress": { "name": "Grace", "address": "grace@example.com" }
                    }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let event = get_event_at(
            &test_client(),
            &endpoints::my_event_at(&server.uri(), "AAMk/ab+c="),
        )
        .await
        .unwrap();

        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["attendees"][0]["type"], "required");
        assert_eq!(json["attendees"][0]["status"]["response"], "accepted");
        assert_eq!(
            json["attendees"][1]["emailAddress"]["address"],
            "grace@example.com"
        );
    }

    async fn forbidden(access_token: &str) -> String {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/calendarView"))
            .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
                "error": {
                    "code": "ErrorAccessDenied",
                    "message": "Access is denied. Check credentials and try again."
                }
            })))
            .mount(&server)
            .await;

        let client = client_with_token(access_token);
        let url = endpoints::my_calendar_view_at(&server.uri());
        let err = client.get::<Event>(&url, &[]).await.unwrap_err();
        // Not from the environment, whatever the variable holds where the tests run.
        let err = with_calendar_scope_hint(&client, err, false);

        assert_eq!(err.exit_code(), 4);
        assert_eq!(err.error_code(), "PERMISSION_DENIED");
        err.to_string()
    }

    #[tokio::test]
    async fn a_403_without_the_scope_says_which_scope_and_how_to_log_in_with_it() {
        let token = jwt_with(serde_json::json!({ "scp": "User.Read Chat.ReadWrite" }));
        let message = forbidden(&token).await;

        assert!(message.contains("ErrorAccessDenied"), "{message}");
        assert!(message.contains("need the delegated Microsoft Graph permission Calendars.Read"));
        // The login replaces the token, so it asks again for every scope this one has.
        assert!(
            message.contains(
                "teams --profile default auth login --scopes \"User.Read Chat.ReadWrite \
                 offline_access Calendars.Read\""
            ),
            "{message}"
        );
        // The general hint for a 403 would only repeat it.
        assert_eq!(message.matches("Hint:").count(), 1, "{message}");
    }

    /// Without the profile, the login would replace another profile's token.
    #[test]
    fn the_login_hint_names_the_profile_in_use() {
        let mut client = client_with_token(&jwt_with(serde_json::json!({ "scp": "User.Read" })));
        client.token.profile = "work".into();
        let err =
            with_calendar_scope_hint(&client, TeamsError::PermissionDenied("no".into()), false);
        assert!(
            err.to_string().contains("teams --profile work auth login"),
            "{err}"
        );
    }

    /// `Calendars.ReadBasic` leaves out fields these commands print.
    #[tokio::test]
    async fn a_403_with_only_the_basic_calendar_scope_still_names_the_full_one() {
        let token = jwt_with(serde_json::json!({ "scp": "User.Read Calendars.ReadBasic" }));
        let message = forbidden(&token).await;
        assert!(message.contains("calendar commands need"), "{message}");
    }

    /// The mocks answer with every field whatever was asked for, so a field dropped from
    /// `$select` would otherwise go unnoticed.
    #[test]
    fn the_requests_ask_for_the_fields_the_commands_read() {
        let listed = [
            "id",
            "subject",
            "start",
            "end",
            "isAllDay",
            "showAs",
            "responseStatus",
            "isCancelled",
            "isOrganizer",
            "isOnlineMeeting",
            "onlineMeeting",
            "organizer",
            "location",
        ];
        for select in [LIST_SELECT, GET_SELECT] {
            for field in listed {
                assert!(select.split(',').any(|f| f == field), "{field}: {select}");
            }
        }
        for field in ["attendees", "bodyPreview"] {
            assert!(GET_SELECT.split(',').any(|f| f == field), "{field}");
        }
    }

    #[test]
    fn the_login_hint_keeps_the_scopes_recorded_with_an_unreadable_token() {
        let mut client = client_with_token("opaque-token");
        client.token.scope = Some("User.Read Files.Read.All".into());
        let err =
            with_calendar_scope_hint(&client, TeamsError::PermissionDenied("no".into()), false);
        assert!(
            err.to_string()
                .contains("\"User.Read Files.Read.All offline_access Calendars.Read\""),
            "{err}"
        );
    }

    /// A token the CLI cannot read (opaque, or from `TEAMS_CLI_ACCESS_TOKEN`) most likely lacks
    /// the scope too.
    #[tokio::test]
    async fn a_403_with_an_unreadable_token_still_names_the_scope() {
        let message = forbidden("opaque-token").await;
        assert!(message.contains("Calendars.Read"), "{message}");
        assert!(
            message.contains(&format!(
                "--scopes \"{DEFAULT_DELEGATED_SCOPES} Calendars.Read\""
            )),
            "{message}"
        );
        assert!(
            message.contains("add any other scopes you use"),
            "{message}"
        );
    }

    /// With the scope already granted, the refusal has another cause and logging in again would
    /// not help.
    #[tokio::test]
    async fn a_403_with_the_scope_granted_gets_no_login_hint() {
        for scp in ["User.Read Calendars.Read", "Calendars.ReadWrite"] {
            let message = forbidden(&jwt_with(serde_json::json!({ "scp": scp }))).await;
            assert!(
                !message.contains("calendar commands need"),
                "{scp}: {message}"
            );
        }
    }

    /// The docs spell out the login the hint gives; a change to the default scopes must reach
    /// them, or following the docs would drop a scope the other commands need.
    #[test]
    fn the_documented_login_carries_the_default_scopes_and_the_calendar_scope() {
        let login =
            format!("teams auth login --scopes \"{DEFAULT_DELEGATED_SCOPES} {CALENDAR_SCOPE}\"");
        for doc in ["README.md", "docs/auth.md"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(doc);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(&login), "{doc} lacks `{login}`");
        }
    }

    #[tokio::test]
    async fn other_errors_pass_through_unchanged() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/events/missing"))
            .respond_with(ResponseTemplate::new(404).set_body_string("ErrorItemNotFound"))
            .mount(&server)
            .await;

        let err = get_event_at(
            &test_client(),
            &endpoints::my_event_at(&server.uri(), "missing"),
        )
        .await
        .unwrap_err();
        assert_eq!(err.exit_code(), 5);
        assert!(!err.to_string().contains("Calendars.Read"));
    }
}
