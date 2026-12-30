use clap::{Args, Subcommand, ValueEnum};
use jiff::{tz::TimeZone, Timestamp};
use std::time::Instant;

use crate::api::{self, GraphClient};
use crate::auth;
use crate::config::ConfigFile;
use crate::error::{Result, TeamsError};
use crate::models::calendar::{BusyInterval, DateTimeTimeZone, Event, FreeSlot};
use crate::models::common::Page;
use crate::output::{self, OutputFormat};

use super::calendar_slots as slots;

/// The time range and zone every range command takes.
#[derive(Debug, Args)]
pub struct RangeArgs {
    /// Start of the range, ISO 8601: with an offset (2026-01-15T09:00:00Z), or without one
    /// (2026-01-15T09:00, 2026-01-15) to mean the --tz zone [default: now]
    #[arg(long)]
    from: Option<String>,
    /// End of the range, in the same forms; a bare date is the start of that day [default: the
    /// end of the day --from is in]
    #[arg(long)]
    to: Option<String>,
    /// IANA time zone for the times printed and for times given without an offset, such as
    /// Europe/London [default: the system time zone, or UTC if it has no name]
    #[arg(long, value_name = "IANA_NAME")]
    tz: Option<String>,
}

impl RangeArgs {
    fn resolve(&self, now: Timestamp) -> Result<Range> {
        let tz = slots::resolve_tz(self.tz.as_deref())?;
        let (from, to) = slots::resolve_range(self.from.as_deref(), self.to.as_deref(), &tz, now)?;
        Ok(Range { from, to, tz })
    }
}

struct Range {
    from: Timestamp,
    to: Timestamp,
    tz: TimeZone,
}

/// The signed-in user's answer to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ResponseFilter {
    /// Accepted
    Accepted,
    /// Tentatively accepted
    Tentative,
    /// Events you organize, appointments with no attendees included
    Organizer,
    /// Declined
    Declined,
    /// Not answered
    None,
}

impl ResponseFilter {
    fn matches(self, event: &Event) -> bool {
        let response = event.response();
        let answers: &[&str] = match self {
            Self::Accepted => &["accepted"],
            Self::Tentative => &["tentativelyAccepted"],
            Self::Organizer => return event.organized(),
            Self::Declined => &["declined"],
            Self::None if event.organized() => return false,
            Self::None => &["none", "notResponded"],
        };
        answers
            .iter()
            .any(|answer| response.eq_ignore_ascii_case(answer))
    }
}

/// How an event shows in the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShowAsFilter {
    Busy,
    Tentative,
    Free,
    /// Out of office
    Oof,
    #[value(name = "workingElsewhere", alias = "working-elsewhere")]
    WorkingElsewhere,
}

impl ShowAsFilter {
    fn matches(self, event: &Event) -> bool {
        let show_as = match self {
            Self::Busy => "busy",
            Self::Tentative => "tentative",
            Self::Free => "free",
            Self::Oof => "oof",
            Self::WorkingElsewhere => "workingElsewhere",
        };
        event
            .show_as
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(show_as))
    }
}

#[derive(Debug, Subcommand)]
pub enum CalendarCommand {
    /// List the events in a time range, with each occurrence of a recurring meeting
    ///
    /// Reads your default calendar with Graph's calendarView. Needs the delegated permission
    /// Calendars.Read, which is not in the default login scopes: sign in with
    /// `teams auth login --scopes "... Calendars.Read"`.
    ///
    /// Prints every event in the range, whatever --page-size is, so --all-pages is not needed.
    List {
        #[command(flatten)]
        range: RangeArgs,
        /// Only events you answered this way (repeatable)
        #[arg(long, value_enum)]
        response: Vec<ResponseFilter>,
        /// Only events shown this way in the calendar (repeatable)
        #[arg(long, value_enum)]
        show_as: Vec<ShowAsFilter>,
        /// Include cancelled events, which are left out by default
        #[arg(long)]
        include_cancelled: bool,
    },
    /// Get one event, with its attendees and their responses
    Get {
        /// Event ID, from `calendar list --output json`
        event_id: String,
        /// IANA time zone for the event's times, such as Europe/London [default: the system
        /// time zone]
        #[arg(long, value_name = "IANA_NAME")]
        tz: Option<String>,
    },
    /// List the gaps of at least --duration minutes between the events that block your time
    ///
    /// An event blocks when you organize it or have accepted or tentatively accepted it, and it
    /// is not cancelled and not shown as free or working elsewhere. Events you declined or have
    /// not answered do not block. All-day events follow the same rule. Every event in the range
    /// is read, whatever --page-size is. The whole range counts: working hours are not applied, so
    /// give --from and --to for the hours you mean.
    Free {
        #[command(flatten)]
        range: RangeArgs,
        /// Shortest gap to report, in minutes
        #[arg(long, value_name = "MINUTES", value_parser = clap::value_parser!(i64).range(1..))]
        duration: i64,
        /// Let events you tentatively accepted, or that show as tentative, not block
        #[arg(long)]
        ignore_tentative: bool,
    },
    /// List the busy intervals in a time range, with the events behind each
    ///
    /// The same events block as for `calendar free`. Events that overlap or follow one another
    /// without a gap are one interval, clipped to the range.
    Busy {
        #[command(flatten)]
        range: RangeArgs,
        /// Let events you tentatively accepted, or that show as tentative, not block
        #[arg(long)]
        ignore_tentative: bool,
    },
}

pub async fn run(
    cmd: CalendarCommand,
    config: &ConfigFile,
    profile: &str,
    format: OutputFormat,
) -> Result<()> {
    // Arguments are checked first, so a mistyped one is a usage error rather than a sign-in
    // prompt. Whole seconds keep the minutes counted from now in step with the times printed.
    let now = Timestamp::now();
    let now = Timestamp::from_second(now.as_second()).unwrap_or(now);
    let plan = match &cmd {
        CalendarCommand::List { range, .. }
        | CalendarCommand::Free { range, .. }
        | CalendarCommand::Busy { range, .. } => Plan::Range(range.resolve(now)?),
        CalendarCommand::Get { event_id, tz } => {
            check_event_id(event_id)?;
            Plan::Zone(slots::resolve_tz(tz.as_deref())?)
        }
    };

    let token = auth::resolve_token(profile).await?;
    let client = GraphClient::new(token, &config.network)?;
    api::calendar::require_signed_in_user(&client)?;
    let start = Instant::now();

    match (cmd, plan) {
        (
            CalendarCommand::List {
                response,
                show_as,
                include_cancelled,
                ..
            },
            Plan::Range(range),
        ) => {
            let (from, to) = slots::fetch_range(range.from, range.to, &range.tz);
            let events = api::calendar::list_events(&client, from, to).await?;
            let events = events_in_range(events, &range);
            let mut page = Page {
                items: filter_events(events, &response, &show_as, include_cancelled),
                next_link: None,
            };
            if format == OutputFormat::Human {
                output::table::print_table(
                    vec![
                        "Start",
                        "End",
                        "Subject",
                        "Show as",
                        "Response",
                        "Organizer",
                        "Online",
                    ],
                    page.items.iter().map(|e| event_row(e, &range.tz)).collect(),
                );
            } else {
                for event in &mut page.items {
                    slots::localize(event, &range.tz);
                }
                output::print_success_page(format, &page, start);
            }
        }

        (CalendarCommand::Get { event_id, .. }, Plan::Zone(tz)) => {
            let mut event = api::calendar::get_event(&client, &event_id).await?;
            slots::localize(&mut event, &tz);
            output::print_success(format, &event, start);
        }

        (
            CalendarCommand::Free {
                duration,
                ignore_tentative,
                ..
            },
            Plan::Range(range),
        ) => {
            let (from, to) = slots::fetch_range(range.from, range.to, &range.tz);
            let events = api::calendar::list_events(&client, from, to).await?;
            let busy = slots::busy(&events, range.from, range.to, &range.tz, ignore_tentative)?;
            let free: Vec<FreeSlot> =
                slots::free(&busy, range.from, range.to, slots::minimum_gap(duration))
                    .into_iter()
                    .map(|(from, to)| slots::free_slot(from, to, &range.tz))
                    .collect();
            if format == OutputFormat::Human {
                output::table::print_table(
                    vec!["Start", "End", "Minutes"],
                    free.iter()
                        .map(|slot| {
                            vec![
                                table_instant(&slot.start, &range.tz),
                                table_instant(&slot.end, &range.tz),
                                slot.duration_minutes.to_string(),
                            ]
                        })
                        .collect(),
                );
            } else {
                output::print_success_list(format, &free, start);
            }
        }

        (
            CalendarCommand::Busy {
                ignore_tentative, ..
            },
            Plan::Range(range),
        ) => {
            let (from, to) = slots::fetch_range(range.from, range.to, &range.tz);
            let events = api::calendar::list_events(&client, from, to).await?;
            let busy: Vec<BusyInterval> =
                slots::busy(&events, range.from, range.to, &range.tz, ignore_tentative)?
                    .iter()
                    .map(|interval| slots::busy_interval(interval, &range.tz))
                    .collect();
            if format == OutputFormat::Human {
                output::table::print_table(
                    vec!["Start", "End", "Minutes", "Events"],
                    busy.iter()
                        .map(|interval| {
                            vec![
                                table_instant(&interval.start, &range.tz),
                                table_instant(&interval.end, &range.tz),
                                interval.duration_minutes.to_string(),
                                interval
                                    .events
                                    .iter()
                                    .map(|event| event.subject.as_deref().unwrap_or("(no subject)"))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ]
                        })
                        .collect(),
                );
            } else {
                output::print_success_list(format, &busy, start);
            }
        }

        // `plan` is built from `cmd` above, so the two always agree.
        (CalendarCommand::Get { .. }, Plan::Range(_)) | (_, Plan::Zone(_)) => {
            unreachable!("calendar command and its plan disagree")
        }
    }
    Ok(())
}

/// What a command needs worked out before it signs in.
enum Plan {
    Range(Range),
    Zone(TimeZone),
}

/// Refuse an ID that would address something other than an event: an empty one the whole
/// collection, a dot segment its parent.
fn check_event_id(event_id: &str) -> Result<()> {
    if matches!(event_id.trim(), "" | "." | "..") {
        return Err(TeamsError::InvalidInput(format!(
            "`{event_id}` is not an event ID; `teams calendar list --output json` prints them"
        )));
    }
    Ok(())
}

/// Drop the events that only the wider [`slots::fetch_range`] brought in, and order the rest by
/// when they start for the reader: an all-day event starts at local midnight, not UTC's. An event
/// whose times cannot be read is kept, last.
fn events_in_range(events: Vec<Event>, range: &Range) -> Vec<Event> {
    let mut placed: Vec<_> = events
        .into_iter()
        .map(|event| (slots::event_span(&event, &range.tz), event))
        .filter(|(span, _)| {
            span.is_none_or(|(start, end)| slots::overlaps(start, end, range.from, range.to))
        })
        .collect();
    placed.sort_by_key(|(span, _)| span.map_or(Timestamp::MAX, |(start, _)| start));
    placed.into_iter().map(|(_, event)| event).collect()
}

/// Apply `calendar list`'s client-side filters. An empty filter list lets every value through.
fn filter_events(
    events: Vec<Event>,
    response: &[ResponseFilter],
    show_as: &[ShowAsFilter],
    include_cancelled: bool,
) -> Vec<Event> {
    events
        .into_iter()
        .filter(|event| include_cancelled || !event.cancelled())
        .filter(|event| response.is_empty() || response.iter().any(|f| f.matches(event)))
        .filter(|event| show_as.is_empty() || show_as.iter().any(|f| f.matches(event)))
        .collect()
}

fn event_row(event: &Event, tz: &TimeZone) -> Vec<String> {
    let all_day = event.all_day();
    let mut subject = event.subject.clone().unwrap_or_default();
    if event.cancelled() {
        subject.push_str(" (cancelled)");
    }
    vec![
        table_event_time(event.start.as_ref(), all_day, tz),
        table_event_end(event, tz),
        subject,
        event.show_as.clone().unwrap_or_default(),
        event.response().to_string(),
        event
            .organizer
            .as_ref()
            .and_then(|organizer| organizer.email_address.as_ref())
            .and_then(|email| email.name.clone().or_else(|| email.address.clone()))
            .unwrap_or_default(),
        if event.is_online_meeting.unwrap_or(false) {
            "yes".to_string()
        } else {
            String::new()
        },
    ]
}

/// `2026-12-22 09:00 +00:00` for a table cell; an all-day event shows its date alone.
fn table_event_time(time: Option<&DateTimeTimeZone>, all_day: bool, tz: &TimeZone) -> String {
    let Some(time) = time else {
        return String::new();
    };
    if all_day {
        if let Some(at) = slots::parse_graph_time(&time.date_time) {
            return at.date().to_string();
        }
    }
    slots::event_instant(time, all_day, tz)
        .map(|at| slots::table_instant(at, tz))
        .unwrap_or_else(|| time.date_time.clone())
}

/// Graph ends an all-day event at the midnight after its last day. A date alone would read as one
/// day too many, so the table shows the last day.
fn table_event_end(event: &Event, tz: &TimeZone) -> String {
    let last_day = event
        .all_day()
        .then(|| {
            let start = slots::parse_graph_time(&event.start.as_ref()?.date_time)?.date();
            let end = slots::parse_graph_time(&event.end.as_ref()?.date_time)?.date();
            end.yesterday().ok().map(|day| day.max(start))
        })
        .flatten();
    last_day.map_or_else(
        || table_event_time(event.end.as_ref(), event.all_day(), tz),
        |day| day.to_string(),
    )
}

/// An RFC 3339 instant for a table cell.
fn table_instant(value: &str, tz: &TimeZone) -> String {
    value
        .parse()
        .map(|at| slots::table_instant(at, tz))
        .unwrap_or_else(|_| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, response: &str, show_as: &str, cancelled: bool) -> Event {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "subject": id,
            "start": { "dateTime": "2026-12-22T09:00:00.0000000", "timeZone": "Europe/London" },
            "end": { "dateTime": "2026-12-22T09:30:00.0000000", "timeZone": "Europe/London" },
            "showAs": show_as,
            "responseStatus": { "response": response },
            "isCancelled": cancelled,
        }))
        .unwrap()
    }

    fn calendar() -> Vec<Event> {
        vec![
            event("accepted", "accepted", "busy", false),
            event("maybe", "tentativelyAccepted", "tentative", false),
            event("mine", "organizer", "busy", false),
            event("declined", "declined", "free", false),
            event("unanswered", "notResponded", "tentative", false),
            event("no-answer", "none", "oof", false),
            event("elsewhere", "accepted", "workingElsewhere", false),
            event("cancelled", "accepted", "free", true),
        ]
    }

    fn ids(
        response: &[ResponseFilter],
        show_as: &[ShowAsFilter],
        include_cancelled: bool,
    ) -> Vec<String> {
        filter_events(calendar(), response, show_as, include_cancelled)
            .into_iter()
            .filter_map(|event| event.id)
            .collect()
    }

    #[test]
    fn cancelled_events_are_left_out_unless_asked_for() {
        assert!(!ids(&[], &[], false).contains(&"cancelled".to_string()));
        assert_eq!(ids(&[], &[], false).len(), 7);
        assert_eq!(ids(&[], &[], true).len(), 8);
    }

    #[test]
    fn response_filters_match_graph_answers() {
        use ResponseFilter::*;
        assert_eq!(ids(&[Accepted], &[], false), ["accepted", "elsewhere"]);
        assert_eq!(ids(&[Tentative], &[], false), ["maybe"]);
        assert_eq!(ids(&[Organizer], &[], false), ["mine"]);
        assert_eq!(ids(&[Declined], &[], false), ["declined"]);
        assert_eq!(ids(&[None], &[], false), ["unanswered", "no-answer"]);
        // Repeating the flag widens the match.
        assert_eq!(
            ids(&[Accepted, Organizer], &[], false),
            ["accepted", "mine", "elsewhere"]
        );
    }

    #[test]
    fn an_event_you_organize_is_not_an_unanswered_invitation() {
        let mut own = event("own", "none", "busy", false);
        own.is_organizer = Some(true);
        assert!(ResponseFilter::Organizer.matches(&own));
        assert!(!ResponseFilter::None.matches(&own));
    }

    #[test]
    fn show_as_filters_match_graph_values() {
        use ShowAsFilter::*;
        assert_eq!(ids(&[], &[Busy], false), ["accepted", "mine"]);
        assert_eq!(ids(&[], &[Tentative], false), ["maybe", "unanswered"]);
        assert_eq!(ids(&[], &[Free], false), ["declined"]);
        assert_eq!(ids(&[], &[Free], true), ["declined", "cancelled"]);
        assert_eq!(ids(&[], &[Oof], false), ["no-answer"]);
        assert_eq!(ids(&[], &[WorkingElsewhere], false), ["elsewhere"]);
    }

    #[test]
    fn response_and_show_as_filters_both_have_to_match() {
        assert_eq!(
            ids(
                &[ResponseFilter::Accepted, ResponseFilter::Organizer],
                &[ShowAsFilter::Busy],
                false
            ),
            ["accepted", "mine"]
        );
        assert!(ids(&[ResponseFilter::Declined], &[ShowAsFilter::Busy], false).is_empty());
    }

    #[test]
    fn table_rows_show_local_times_and_mark_all_day_and_cancelled_events() {
        let tz = TimeZone::get("Europe/Paris").unwrap();
        let row = event_row(&event("Standup", "accepted", "busy", false), &tz);
        // The event is at 09:00 in London.
        assert_eq!(row[0], "2026-12-22 10:00 +01:00");
        assert_eq!(row[1], "2026-12-22 10:30 +01:00");
        assert_eq!(row[2], "Standup");
        assert_eq!(row[4], "accepted");

        let mut leave = event("Leave", "organizer", "oof", true);
        leave.is_all_day = Some(true);
        let graph_day = |day: &str| DateTimeTimeZone {
            date_time: format!("{day}T00:00:00.0000000"),
            time_zone: Some("UTC".into()),
        };
        leave.start = Some(graph_day("2026-12-22"));
        // Graph gives the midnight after the last day; the table shows the last day.
        for (end, shown) in [("2026-12-23", "2026-12-22"), ("2026-12-25", "2026-12-24")] {
            leave.end = Some(graph_day(end));
            assert_eq!(event_row(&leave, &tz)[1], shown);
        }
        let row = event_row(&leave, &tz);
        assert_eq!(row[0], "2026-12-22");
        assert_eq!(row[2], "Leave (cancelled)");

        assert_eq!(
            table_instant("2026-12-22T09:00:00+00:00", &tz),
            "2026-12-22 10:00 +01:00"
        );
    }
}
