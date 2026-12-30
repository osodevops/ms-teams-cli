//! Time arithmetic for the `calendar` commands: reading the times a user types, placing Graph's
//! events on the timeline, and working out busy intervals and the gaps between them.
//!
//! Nothing here calls Graph, so all of it is tested with fixed instants.

use jiff::{
    civil::{Date, DateTime, Time},
    tz::{AmbiguousOffset, TimeZone, TimeZoneDatabase},
    SignedDuration, Timestamp,
};

use crate::error::{Result, TeamsError};
use crate::models::calendar::{BusyEvent, BusyInterval, DateTimeTimeZone, Event, FreeSlot};

/// The zone for `--tz`: the name given, else the system's, else UTC with a warning. Output names
/// the zone, so a system zone without a name is no use here.
pub fn resolve_tz(arg: Option<&str>) -> Result<TimeZone> {
    if let Some(name) = arg {
        return parse_tz(name);
    }
    let system = TimeZone::system()
        .iana_name()
        .and_then(|name| parse_tz(name).ok());
    Ok(system.unwrap_or_else(|| {
        eprintln!(
            "warning: the system time zone has no IANA name, so times are in UTC; \
             pass --tz to choose a zone"
        );
        TimeZone::UTC
    }))
}

/// The zone `name` stands for in `system`, else in the bundled data. Some Linux systems leave out
/// older names, such as `US/Eastern`, unless a further package is installed.
fn find_zone(system: &TimeZoneDatabase, name: &str) -> Option<TimeZone> {
    system
        .get(name)
        .or_else(|_| TimeZoneDatabase::bundled().get(name))
        .ok()
}

pub fn parse_tz(name: &str) -> Result<TimeZone> {
    find_zone(jiff::tz::db(), name.trim())
        // `Etc/Unknown` is a zone with no name and no rules.
        .filter(|tz| tz.iana_name().is_some())
        .ok_or_else(|| {
            TeamsError::InvalidInput(format!(
                "`{name}` is not an IANA time zone name; use one such as Europe/London or UTC"
            ))
        })
}

/// The name [`resolve_tz`] found the zone by.
pub fn tz_name(tz: &TimeZone) -> &str {
    tz.iana_name().unwrap_or("UTC")
}

/// The instant a wall-clock time in `tz` names. A time the clocks repeat (the hour after they go
/// back) is read as its first occurrence; one they skip names no instant.
fn local_instant(local: DateTime, tz: &TimeZone) -> Option<Timestamp> {
    let found = tz.to_ambiguous_zoned_datetime(local);
    if matches!(found.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    Some(found.earlier().ok()?.timestamp())
}

/// Start of `date` in `tz`. Where the clocks skip midnight, the day starts when they resume.
fn start_of_day(date: Date, tz: &TimeZone) -> Option<Timestamp> {
    Some(date.to_zoned_datetime(tz.clone()).ok()?.timestamp())
}

/// Refuse a year Graph cannot take. Its times run from year 1 to 9999; a year less at each end
/// leaves room to add or take a day.
fn check_year(value: &str, year: i16) -> Result<()> {
    if (2..=9998).contains(&year) {
        return Ok(());
    }
    Err(TeamsError::InvalidInput(format!(
        "`{value}` is out of range: use a year from 0002 to 9998"
    )))
}

/// Read a `--from` / `--to` value: RFC 3339 with an offset, or a date-time or date without one,
/// which is read in `tz`. A bare date is the start of that day.
pub fn parse_instant(value: &str, tz: &TimeZone) -> Result<Timestamp> {
    let value = value.trim();
    let skipped = || {
        TeamsError::InvalidInput(format!(
            "`{value}` does not exist in {}: the clocks skip it. Give a UTC offset or another \
             time",
            tz_name(tz)
        ))
    };
    if let Ok(at) = value.parse::<Timestamp>() {
        check_year(value, TimeZone::UTC.to_datetime(at).year())?;
        return Ok(at);
    }
    let unreadable = || {
        TeamsError::InvalidInput(format!(
            "`{value}` is not a time this command reads. Use ISO 8601: 2026-01-15T09:00:00Z, \
         2026-01-15T09:00:00+01:00, or without an offset (2026-01-15T09:00, 2026-01-15) to mean \
         the --tz time zone"
        ))
    };
    // `%Y` would take `26-01-15` for a day in the year 26.
    if value.bytes().take_while(u8::is_ascii_digit).count() != 4 {
        return Err(unreadable());
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(local) = DateTime::strptime(format, value) {
            check_year(value, local.year())?;
            return local_instant(local, tz).ok_or_else(skipped);
        }
    }
    if let Ok(date) = Date::strptime("%Y-%m-%d", value) {
        check_year(value, date.year())?;
        // Samoa skipped a whole day; the start of the next one is not the day asked for.
        return start_of_day(date, tz)
            .filter(|&at| tz.to_datetime(at).date() == date)
            .ok_or_else(skipped);
    }
    Err(unreadable())
}

/// The range to query. Without `--from` it starts at `now`; without `--to` it ends at the end of
/// the day it starts on, in `tz`.
pub fn resolve_range(
    from: Option<&str>,
    to: Option<&str>,
    tz: &TimeZone,
    now: Timestamp,
) -> Result<(Timestamp, Timestamp)> {
    let from = match from {
        Some(value) => parse_instant(value, tz)?,
        None => now,
    };
    let to = match to {
        Some(value) => parse_instant(value, tz)?,
        None => {
            let day = tz.to_datetime(from).date();
            day.tomorrow()
                .ok()
                .and_then(|next| start_of_day(next, tz))
                .ok_or_else(|| {
                    TeamsError::InvalidInput(format!("give --to: {day} has no next day"))
                })?
        }
    };
    if to <= from {
        return Err(TeamsError::InvalidInput(format!(
            "--to ({}) must be after --from ({})",
            format_instant(to, tz),
            format_instant(from, tz)
        )));
    }
    Ok((from, to))
}

/// The range to ask Graph for so that it returns every event between `from` and `to`.
///
/// Graph keeps an all-day event on its UTC days, but it covers those days wherever the reader is.
/// On the evening of the 22nd in New York, already the 23rd in UTC, Graph would leave out leave
/// on the 22nd. The range therefore reaches into the UTC day of each end's local date. That can
/// bring in events outside `from` and `to`; [`overlaps`] tells them apart.
pub fn fetch_range(from: Timestamp, to: Timestamp, tz: &TimeZone) -> (Timestamp, Timestamp) {
    let second = SignedDuration::from_secs(1);
    let utc_day = |date: Date| start_of_day(date, &TimeZone::UTC);
    let first_day_ends = tz
        .to_datetime(from)
        .date()
        .tomorrow()
        .ok()
        .and_then(utc_day);
    // `to` is not in the range: at midnight, the last day is the one before.
    let last_day_starts = utc_day(tz.to_datetime(to - SignedDuration::from_nanos(1)).date());
    (
        first_day_ends.map_or(from, |end| from.min(end - second)),
        last_day_starts.map_or(to, |start| to.max(start + second)),
    )
}

/// Whether an event from `start` to `end` takes place between `from` and `to`. One that only
/// touches the range does not; one with no length does if it falls inside.
pub fn overlaps(start: Timestamp, end: Timestamp, from: Timestamp, to: Timestamp) -> bool {
    start < to && (end > from || (start == end && start == from))
}

/// Rewrite an event's times, which Graph gave in UTC, as wall-clock times in `tz`. An all-day
/// event keeps its dates. A time that cannot be read is left as it came.
pub fn localize(event: &mut Event, tz: &TimeZone) {
    let all_day = event.all_day();
    for time in [&mut event.start, &mut event.end].into_iter().flatten() {
        if !all_day {
            let Some(at) = event_instant(time, false, tz) else {
                continue;
            };
            time.date_time = tz
                .to_datetime(at)
                .strftime("%Y-%m-%dT%H:%M:%S%.7f")
                .to_string();
        }
        time.time_zone = Some(tz_name(tz).to_string());
    }
}

/// RFC 3339 with the offset `tz` has at that instant.
pub fn format_instant(at: Timestamp, tz: &TimeZone) -> String {
    at.display_with_offset(tz.to_offset(at)).to_string()
}

/// `2026-12-22 09:00 +00:00` for a table cell. The offset tells apart the two passes through the
/// hour that the clocks repeat.
pub fn table_instant(at: Timestamp, tz: &TimeZone) -> String {
    at.to_zoned_datetime(tz.clone())
        .strftime("%Y-%m-%d %H:%M %:z")
        .to_string()
}

/// Graph's `2026-12-22T09:00:00.0000000`.
pub fn parse_graph_time(value: &str) -> Option<DateTime> {
    value.parse().ok()
}

/// The instant one end of an event falls on, or `None` when Graph's answer does not say.
pub fn event_instant(time: &DateTimeTimeZone, all_day: bool, tz: &TimeZone) -> Option<Timestamp> {
    let local = parse_graph_time(&time.date_time)?;
    // An all-day event has no zone of its own: Graph gives midnight to midnight whichever zone
    // the request asks for, and it covers those calendar days wherever the reader is.
    if all_day && local.time() == Time::midnight() {
        return start_of_day(local.date(), tz);
    }
    let zone = match time.time_zone.as_deref() {
        Some(name) => find_zone(jiff::tz::db(), name)?,
        None => TimeZone::UTC,
    };
    local_instant(local, &zone)
}

/// When an event starts and ends. `tz` places all-day events; the rest carry their own zone.
pub fn event_span(event: &Event, tz: &TimeZone) -> Option<(Timestamp, Timestamp)> {
    let all_day = event.all_day();
    let start = event_instant(event.start.as_ref()?, all_day, tz)?;
    let end = event_instant(event.end.as_ref()?, all_day, tz)?;
    Some((start, end))
}

/// Whether the event's answer or its show-as is tentative.
fn is_tentative(event: &Event) -> bool {
    event.response().eq_ignore_ascii_case("tentativelyAccepted")
        || event
            .show_as
            .as_deref()
            .is_some_and(|show_as| show_as.eq_ignore_ascii_case("tentative"))
}

/// Whether an event takes up time: one the user organizes, accepted or tentatively accepted, that
/// is not cancelled and not shown as free or working elsewhere. `ignore_tentative` lets tentative
/// ones go.
///
/// Working elsewhere says where the user is, not that they are taken: Graph's `getSchedule` merges
/// it with free, and an all-day "working from home" would otherwise leave no free time that day.
pub fn blocks(event: &Event, ignore_tentative: bool) -> bool {
    if event.cancelled() {
        return false;
    }
    if event.show_as.as_deref().is_some_and(|show_as| {
        ["free", "workingElsewhere"]
            .iter()
            .any(|open| show_as.eq_ignore_ascii_case(open))
    }) {
        return false;
    }
    let response = event.response();
    let committed = event.organized()
        || ["accepted", "tentativelyAccepted"]
            .iter()
            .any(|answer| response.eq_ignore_ascii_case(answer));
    committed && !(ignore_tentative && is_tentative(event))
}

/// A stretch of blocking events with no gap between them.
#[derive(Debug, Clone)]
pub struct Busy<'a> {
    pub start: Timestamp,
    pub end: Timestamp,
    /// The events and their own spans, by start time.
    pub events: Vec<(&'a Event, Timestamp, Timestamp)>,
}

/// The blocking events between `from` and `to`, merged where they overlap or touch, and clipped
/// to the range. A blocking event whose times cannot be read is an error: leaving it out would
/// show its time as free.
pub fn busy<'a>(
    events: &'a [Event],
    from: Timestamp,
    to: Timestamp,
    tz: &TimeZone,
    ignore_tentative: bool,
) -> Result<Vec<Busy<'a>>> {
    let mut spans: Vec<(&Event, Timestamp, Timestamp)> = Vec::new();
    for event in events {
        if !blocks(event, ignore_tentative) {
            continue;
        }
        let (start, end) = event_span(event, tz).ok_or_else(|| unplaced(event))?;
        // A zero-length event takes no time anywhere.
        if start < end && overlaps(start, end, from, to) {
            spans.push((event, start, end));
        }
    }
    spans.sort_by_key(|(_, start, end)| (*start, *end));

    let mut merged: Vec<Busy> = Vec::new();
    for span in spans {
        let (start, end) = (span.1.max(from), span.2.min(to));
        match merged.last_mut() {
            Some(last) if start <= last.end => {
                last.end = last.end.max(end);
                last.events.push(span);
            }
            _ => merged.push(Busy {
                start,
                end,
                events: vec![span],
            }),
        }
    }
    Ok(merged)
}

fn unplaced(event: &Event) -> TeamsError {
    TeamsError::Other(anyhow::anyhow!(
        "Microsoft Graph gave no usable start and end for the event `{}` (ID {}), so free and \
         busy time cannot be worked out",
        event.subject.as_deref().unwrap_or("(no subject)"),
        event.id.as_deref().unwrap_or("unknown")
    ))
}

/// `--duration` as a length of time. One too long to hold is longer than any range, so the
/// longest there is finds the same gaps: none.
pub fn minimum_gap(minutes: i64) -> SignedDuration {
    SignedDuration::try_from_mins(minutes).unwrap_or(SignedDuration::MAX)
}

/// The gaps of at least `min` between `from` and `to` that `busy` leaves. `busy` must be sorted
/// and merged, as [`busy`] returns it.
pub fn free(
    busy: &[Busy],
    from: Timestamp,
    to: Timestamp,
    min: SignedDuration,
) -> Vec<(Timestamp, Timestamp)> {
    let mut gaps = Vec::new();
    let mut cursor = from;
    for interval in busy {
        if interval.start > cursor {
            gaps.push((cursor, interval.start));
        }
        cursor = cursor.max(interval.end);
    }
    if to > cursor {
        gaps.push((cursor, to));
    }
    gaps.retain(|(start, end)| end.duration_since(*start) >= min);
    gaps
}

pub fn free_slot(start: Timestamp, end: Timestamp, tz: &TimeZone) -> FreeSlot {
    FreeSlot {
        start: format_instant(start, tz),
        end: format_instant(end, tz),
        duration_minutes: end.duration_since(start).as_mins(),
    }
}

pub fn busy_interval(busy: &Busy, tz: &TimeZone) -> BusyInterval {
    BusyInterval {
        start: format_instant(busy.start, tz),
        end: format_instant(busy.end, tz),
        duration_minutes: busy.end.duration_since(busy.start).as_mins(),
        events: busy
            .events
            .iter()
            .map(|(event, start, end)| BusyEvent {
                id: event.id.clone(),
                subject: event.subject.clone(),
                start: format_instant(*start, tz),
                end: format_instant(*end, tz),
                is_all_day: event.all_day(),
                show_as: event.show_as.clone(),
                response: event.response().to_string(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::calendar::ResponseStatus;

    fn zone(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    fn london() -> TimeZone {
        zone("Europe/London")
    }

    fn utc(value: &str) -> Timestamp {
        value.parse().unwrap()
    }

    /// An event as Graph returns it when asked for UTC.
    fn event(subject: &str, start: &str, end: &str, response: &str, show_as: &str) -> Event {
        let time = |value: &str| {
            Some(DateTimeTimeZone {
                date_time: format!("{value}.0000000"),
                time_zone: Some("UTC".into()),
            })
        };
        serde_json::from_value::<Event>(serde_json::json!({ "id": subject, "subject": subject }))
            .map(|mut event| {
                event.start = time(start);
                event.end = time(end);
                event.show_as = Some(show_as.into());
                event.response_status = Some(ResponseStatus {
                    response: Some(response.into()),
                    time: None,
                });
                event
            })
            .unwrap()
    }

    fn meeting(subject: &str, start: &str, end: &str) -> Event {
        event(subject, start, end, "accepted", "busy")
    }

    fn day() -> (Timestamp, Timestamp) {
        (utc("2026-12-22T09:00:00Z"), utc("2026-12-22T17:00:00Z"))
    }

    fn slots(events: &[Event], minutes: i64, ignore_tentative: bool) -> Vec<(String, String)> {
        let (from, to) = day();
        let busy = busy(events, from, to, &TimeZone::UTC, ignore_tentative).unwrap();
        free(&busy, from, to, SignedDuration::from_mins(minutes))
            .into_iter()
            .map(|(start, end)| {
                (
                    start.strftime("%H:%M").to_string(),
                    end.strftime("%H:%M").to_string(),
                )
            })
            .collect()
    }

    fn pairs(slots: &[(&str, &str)]) -> Vec<(String, String)> {
        slots
            .iter()
            .map(|(start, end)| (start.to_string(), end.to_string()))
            .collect()
    }

    #[test]
    fn an_empty_calendar_is_one_gap() {
        assert_eq!(slots(&[], 30, false), pairs(&[("09:00", "17:00")]));
    }

    #[test]
    fn gaps_lie_between_meetings_and_at_both_ends() {
        let events = [
            meeting("a", "2026-12-22T10:00:00", "2026-12-22T11:00:00"),
            meeting("b", "2026-12-22T14:00:00", "2026-12-22T14:30:00"),
        ];
        assert_eq!(
            slots(&events, 30, false),
            pairs(&[("09:00", "10:00"), ("11:00", "14:00"), ("14:30", "17:00")])
        );
    }

    #[test]
    fn a_gap_shorter_than_the_duration_is_left_out_and_an_exact_fit_kept() {
        let events = [
            meeting("a", "2026-12-22T09:30:00", "2026-12-22T10:00:00"),
            meeting("b", "2026-12-22T11:00:00", "2026-12-22T16:59:00"),
        ];
        // 09:00-09:30 is 30 minutes, 10:00-11:00 is exactly 60, 16:59-17:00 is one.
        assert_eq!(slots(&events, 60, false), pairs(&[("10:00", "11:00")]));
        assert_eq!(slots(&events, 61, false), pairs(&[]));
    }

    #[test]
    fn a_duration_longer_than_any_range_finds_no_gap() {
        let (from, to) = day();
        assert_eq!(minimum_gap(30), SignedDuration::from_mins(30));
        assert!(free(&[], from, to, minimum_gap(i64::MAX)).is_empty());
    }

    #[test]
    fn overlapping_and_nested_meetings_merge_into_one_busy_interval() {
        let events = [
            meeting("long", "2026-12-22T10:00:00", "2026-12-22T12:00:00"),
            meeting("nested", "2026-12-22T10:30:00", "2026-12-22T11:00:00"),
            meeting("overlap", "2026-12-22T11:30:00", "2026-12-22T13:00:00"),
        ];
        let (from, to) = day();
        let merged = busy(&events, from, to, &TimeZone::UTC, false).unwrap();
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].start, utc("2026-12-22T10:00:00Z"));
        assert_eq!(merged[0].end, utc("2026-12-22T13:00:00Z"));
        let subjects: Vec<_> = merged[0]
            .events
            .iter()
            .map(|(event, _, _)| event.subject.as_deref().unwrap())
            .collect();
        assert_eq!(subjects, ["long", "nested", "overlap"]);
        assert_eq!(
            slots(&events, 30, false),
            pairs(&[("09:00", "10:00"), ("13:00", "17:00")])
        );
    }

    /// Back-to-back meetings leave no gap, so they are one busy interval, not two with an empty
    /// gap between them.
    #[test]
    fn back_to_back_meetings_merge_and_leave_no_zero_length_gap() {
        let events = [
            meeting("first", "2026-12-22T10:00:00", "2026-12-22T11:00:00"),
            meeting("second", "2026-12-22T11:00:00", "2026-12-22T12:00:00"),
        ];
        let (from, to) = day();
        let merged = busy(&events, from, to, &TimeZone::UTC, false).unwrap();
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].events.len(), 2);
        assert_eq!(
            slots(&events, 1, false),
            pairs(&[("09:00", "10:00"), ("12:00", "17:00")])
        );
    }

    #[test]
    fn events_are_merged_whatever_order_graph_returns_them_in() {
        let events = [
            meeting("late", "2026-12-22T15:00:00", "2026-12-22T16:00:00"),
            meeting("early", "2026-12-22T09:00:00", "2026-12-22T10:00:00"),
        ];
        assert_eq!(
            slots(&events, 30, false),
            pairs(&[("10:00", "15:00"), ("16:00", "17:00")])
        );
    }

    #[test]
    fn meetings_that_cross_the_range_are_clipped_to_it() {
        let events = [
            meeting("before", "2026-12-22T08:00:00", "2026-12-22T09:30:00"),
            meeting("after", "2026-12-22T16:30:00", "2026-12-22T18:00:00"),
            // calendarView includes an event that ends as the range starts.
            meeting("touching", "2026-12-22T08:00:00", "2026-12-22T09:00:00"),
        ];
        let (from, to) = day();
        let merged = busy(&events, from, to, &TimeZone::UTC, false).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].start, from);
        assert_eq!(merged[0].events.len(), 1);
        assert_eq!(merged[1].end, to);
        assert_eq!(slots(&events, 30, false), pairs(&[("09:30", "16:30")]));
    }

    #[test]
    fn a_meeting_covering_the_whole_range_leaves_nothing() {
        let events = [meeting("all", "2026-12-22T08:00:00", "2026-12-22T18:00:00")];
        assert_eq!(slots(&events, 1, false), pairs(&[]));
    }

    #[test]
    fn only_committed_events_not_shown_as_free_block() {
        let at = |response: &str, show_as: &str| {
            event(
                "x",
                "2026-12-22T10:00:00",
                "2026-12-22T11:00:00",
                response,
                show_as,
            )
        };
        assert!(blocks(&at("accepted", "busy"), false));
        assert!(blocks(&at("organizer", "busy"), false));
        assert!(blocks(&at("organizer", "oof"), false));
        assert!(blocks(&at("tentativelyAccepted", "tentative"), false));

        assert!(!blocks(&at("accepted", "free"), false));
        assert!(!blocks(&at("organizer", "free"), false));
        assert!(!blocks(&at("accepted", "workingElsewhere"), false));
        assert!(!blocks(&at("organizer", "workingElsewhere"), false));
        assert!(!blocks(&at("declined", "busy"), false));
        assert!(!blocks(&at("notResponded", "tentative"), false));
        assert!(!blocks(&at("none", "busy"), false));

        let mut cancelled = at("accepted", "busy");
        cancelled.is_cancelled = Some(true);
        assert!(!blocks(&cancelled, false));
    }

    /// `isOrganizer` says whose event it is even where there was no invitation to answer.
    #[test]
    fn an_event_you_organize_blocks_without_a_recorded_answer() {
        let mut own = event(
            "x",
            "2026-12-22T10:00:00",
            "2026-12-22T11:00:00",
            "none",
            "busy",
        );
        assert!(!blocks(&own, false));
        own.is_organizer = Some(true);
        assert!(blocks(&own, false));
        own.response_status = None;
        assert!(blocks(&own, false));
        own.show_as = Some("free".into());
        assert!(!blocks(&own, false));
    }

    #[test]
    fn a_fraction_of_a_second_is_kept() {
        let at = parse_instant("2026-12-22T09:00:00.250Z", &TimeZone::UTC).unwrap();
        assert_eq!(
            format_instant(at, &TimeZone::UTC),
            "2026-12-22T09:00:00.25+00:00"
        );
        let whole = utc("2026-12-22T09:00:00Z");
        assert_eq!(
            format_instant(whole, &TimeZone::UTC),
            "2026-12-22T09:00:00+00:00"
        );
    }

    #[test]
    fn ignore_tentative_frees_tentative_answers_and_tentative_show_as() {
        let events = [
            event(
                "maybe",
                "2026-12-22T10:00:00",
                "2026-12-22T11:00:00",
                "tentativelyAccepted",
                "busy",
            ),
            event(
                "pencilled",
                "2026-12-22T12:00:00",
                "2026-12-22T13:00:00",
                "organizer",
                "tentative",
            ),
            meeting("firm", "2026-12-22T14:00:00", "2026-12-22T15:00:00"),
        ];
        assert_eq!(
            slots(&events, 30, false),
            pairs(&[
                ("09:00", "10:00"),
                ("11:00", "12:00"),
                ("13:00", "14:00"),
                ("15:00", "17:00")
            ])
        );
        assert_eq!(
            slots(&events, 30, true),
            pairs(&[("09:00", "14:00"), ("15:00", "17:00")])
        );
    }

    fn all_day(subject: &str, start: &str, end: &str, show_as: &str) -> Event {
        let mut event = event(
            subject,
            &format!("{start}T00:00:00"),
            &format!("{end}T00:00:00"),
            "organizer",
            show_as,
        );
        event.is_all_day = Some(true);
        event
    }

    /// Outlook creates all-day events shown as free, so a birthday does not take the day.
    #[test]
    fn an_all_day_event_shown_as_free_does_not_block() {
        let events = [all_day("Birthday", "2026-12-22", "2026-12-23", "free")];
        assert_eq!(slots(&events, 30, false), pairs(&[("09:00", "17:00")]));
    }

    /// Someone who marks the day as worked from home still has only their meetings in the way.
    #[test]
    fn an_all_day_working_elsewhere_leaves_the_time_around_meetings() {
        let events = [
            all_day("WFH", "2026-12-22", "2026-12-23", "workingElsewhere"),
            meeting("standup", "2026-12-22T10:00:00", "2026-12-22T11:00:00"),
        ];
        assert_eq!(
            slots(&events, 30, false),
            pairs(&[("09:00", "10:00"), ("11:00", "17:00")])
        );
    }

    #[test]
    fn an_all_day_out_of_office_blocks_the_whole_day() {
        let events = [all_day("Leave", "2026-12-22", "2026-12-23", "oof")];
        assert_eq!(slots(&events, 1, false), pairs(&[]));
    }

    /// Graph gives an all-day event as midnight to midnight with no real zone. In New York the
    /// day runs 05:00Z to 05:00Z, so 02:00Z on the 23rd is still inside it and 06:00Z is not.
    #[test]
    fn an_all_day_event_covers_the_local_day_of_the_requested_zone() {
        let events = [all_day("Leave", "2026-12-22", "2026-12-23", "oof")];
        let tz = &zone("America/New_York");
        let (from, to) = (utc("2026-12-22T00:00:00Z"), utc("2026-12-23T12:00:00Z"));
        let merged = busy(&events, from, to, tz, false).unwrap();
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].start, utc("2026-12-22T05:00:00Z"));
        assert_eq!(merged[0].end, utc("2026-12-23T05:00:00Z"));

        let interval = busy_interval(&merged[0], tz);
        assert_eq!(interval.start, "2026-12-22T00:00:00-05:00");
        assert_eq!(interval.end, "2026-12-23T00:00:00-05:00");
        assert_eq!(interval.duration_minutes, 24 * 60);
        assert!(interval.events[0].is_all_day);
    }

    #[test]
    fn a_multi_day_all_day_event_merges_with_meetings_inside_it() {
        let events = [
            all_day("Conference", "2026-12-21", "2026-12-24", "busy"),
            meeting("Keynote", "2026-12-22T10:00:00", "2026-12-22T11:00:00"),
        ];
        let (from, to) = day();
        let merged = busy(&events, from, to, &TimeZone::UTC, false).unwrap();
        assert_eq!(merged.len(), 1);
        assert_eq!((merged[0].start, merged[0].end), (from, to));
        assert_eq!(merged[0].events.len(), 2);
    }

    #[test]
    fn a_short_year_is_refused() {
        for value in [
            "26-01-15",
            "202-01-15",
            "26-01-15T09:00",
            "26-01-15 09:00:00",
        ] {
            let err = parse_instant(value, &TimeZone::UTC).unwrap_err();
            assert!(err.to_string().contains("ISO 8601"), "{value}: {err}");
        }
    }

    #[test]
    fn an_event_with_no_length_takes_no_time() {
        let events = [meeting(
            "instant",
            "2026-12-22T12:00:00",
            "2026-12-22T12:00:00",
        )];
        assert_eq!(slots(&events, 30, false), pairs(&[("09:00", "17:00")]));
    }

    /// Offering the time of an event that cannot be placed would be a guess.
    #[test]
    fn a_blocking_event_without_usable_times_is_an_error() {
        let (from, to) = day();
        let whole = meeting("Review", "2026-12-22T10:00:00", "2026-12-22T11:00:00");
        let mut no_end = whole.clone();
        no_end.end = None;
        let mut unreadable = whole.clone();
        unreadable.start.as_mut().unwrap().date_time = "soon".into();
        let mut unknown_zone = whole.clone();
        unknown_zone.start.as_mut().unwrap().time_zone = Some("Nowhere/Land".into());
        for event in [&no_end, &unreadable, &unknown_zone] {
            let events = std::slice::from_ref(event);
            let err = busy(events, from, to, &TimeZone::UTC, false).unwrap_err();
            assert!(err.to_string().contains("Review"), "{err}");
        }
        // One that does not block makes no difference.
        no_end.show_as = Some("free".into());
        assert!(busy(&[no_end], from, to, &TimeZone::UTC, false)
            .unwrap()
            .is_empty());
    }

    /// British Columbia stayed on UTC-7 from November 2026. The machine running the tests may not
    /// know that yet, so this reads the bundled zone data.
    #[test]
    fn vancouver_keeps_daylight_time_in_the_winter_of_2026() {
        assert_eq!(
            parse_instant(
                "2026-12-22T09:00",
                &TimeZoneDatabase::bundled()
                    .get("America/Vancouver")
                    .unwrap()
            )
            .unwrap(),
            utc("2026-12-22T16:00:00Z")
        );
    }

    /// The clocks went from 00:00 to 00:15 in Nepal, and Samoa had no 30 December at all.
    #[test]
    fn a_day_without_a_midnight_starts_when_the_clocks_resume() {
        assert_eq!(
            parse_instant("1986-01-01", &zone("Asia/Kathmandu")).unwrap(),
            utc("1985-12-31T18:30:00Z")
        );
        let apia = zone("Pacific/Apia");
        let from = "2011-12-29T20:00";
        let (from, to) =
            resolve_range(Some(from), None, &apia, utc("2026-07-01T00:00:00Z")).unwrap();
        assert_eq!(to.duration_since(from), SignedDuration::from_hours(4));
        let err = parse_instant("2011-12-30", &apia).unwrap_err();
        assert!(err.to_string().contains("does not exist"), "{err}");
    }

    /// The range Graph is asked for has to touch the UTC day of the local date at each end.
    #[test]
    fn the_fetch_range_reaches_the_utc_day_of_each_local_date() {
        // 20:00 to 22:00 on the 22nd in New York.
        let (from, to) = (utc("2026-12-23T01:00:00Z"), utc("2026-12-23T03:00:00Z"));
        assert_eq!(
            fetch_range(from, to, &zone("America/New_York")),
            (utc("2026-12-22T23:59:59Z"), to)
        );
        // 01:00 to 03:00 on the 22nd in Tokyo.
        let (from, to) = (utc("2026-12-21T16:00:00Z"), utc("2026-12-21T18:00:00Z"));
        assert_eq!(
            fetch_range(from, to, &zone("Asia/Tokyo")),
            (from, utc("2026-12-22T00:00:01Z"))
        );
        // All of the 22nd in Tokyo already touches the 22nd in UTC, and has no need of the 23rd.
        let (from, to) = (utc("2026-12-21T15:00:00Z"), utc("2026-12-22T15:00:00Z"));
        assert_eq!(fetch_range(from, to, &zone("Asia/Tokyo")), (from, to));
        // Half a second into the 22nd is on the 22nd.
        let (from, to) = (utc("2026-12-21T14:00:00Z"), utc("2026-12-21T15:00:00.5Z"));
        assert_eq!(
            fetch_range(from, to, &zone("Asia/Tokyo")),
            (from, utc("2026-12-22T00:00:01Z"))
        );
        // A working day in London needs nothing more.
        let (from, to) = day();
        assert_eq!(fetch_range(from, to, &london()), (from, to));
    }

    #[test]
    fn localizing_moves_timed_events_and_keeps_the_dates_of_all_day_ones() {
        let tz = zone("Asia/Tokyo");
        let mut timed = meeting("x", "2026-12-21T23:00:00", "2026-12-22T00:00:00");
        localize(&mut timed, &tz);
        let start = timed.start.unwrap();
        assert_eq!(start.date_time, "2026-12-22T08:00:00.0000000");
        assert_eq!(start.time_zone.as_deref(), Some("Asia/Tokyo"));

        let mut leave = all_day("Leave", "2026-12-22", "2026-12-23", "oof");
        localize(&mut leave, &tz);
        assert_eq!(
            leave.start.unwrap().date_time,
            "2026-12-22T00:00:00.0000000"
        );
        assert_eq!(leave.end.unwrap().time_zone.as_deref(), Some("Asia/Tokyo"));
    }

    /// Without the offset these two would both read 01:30.
    #[test]
    fn table_times_tell_the_repeated_hour_apart() {
        let tz = london();
        assert_eq!(
            table_instant(utc("2026-10-25T00:30:00Z"), &tz),
            "2026-10-25 01:30 +01:00"
        );
        assert_eq!(
            table_instant(utc("2026-10-25T01:30:00Z"), &tz),
            "2026-10-25 01:30 +00:00"
        );
    }

    #[test]
    fn slot_times_carry_the_offset_of_the_zone_across_a_clock_change() {
        // British clocks go forward on 2027-03-28 at 01:00Z.
        let slot = free_slot(
            utc("2027-03-28T00:30:00Z"),
            utc("2027-03-28T01:30:00Z"),
            &london(),
        );
        assert_eq!(slot.start, "2027-03-28T00:30:00+00:00");
        assert_eq!(slot.end, "2027-03-28T02:30:00+01:00");
        assert_eq!(slot.duration_minutes, 60);
    }

    #[test]
    fn instants_are_read_with_an_offset_or_in_the_zone() {
        let summer = utc("2026-07-01T08:00:00Z");
        assert_eq!(
            parse_instant("2026-07-01T09:00:00+01:00", &TimeZone::UTC).unwrap(),
            summer
        );
        assert_eq!(
            parse_instant("2026-07-01T08:00:00Z", &london()).unwrap(),
            summer
        );
        assert_eq!(
            parse_instant("2026-07-01T09:00", &london()).unwrap(),
            summer
        );
        assert_eq!(
            parse_instant("2026-07-01T09:00:00", &london()).unwrap(),
            summer
        );
        assert_eq!(
            parse_instant("2026-07-01 09:00", &london()).unwrap(),
            summer
        );
        assert_eq!(
            parse_instant("2026-07-01", &london()).unwrap(),
            utc("2026-06-30T23:00:00Z")
        );
    }

    #[test]
    fn a_time_the_clocks_skip_or_an_unreadable_one_is_invalid_input() {
        let skipped = parse_instant("2027-03-28T01:30", &london()).unwrap_err();
        assert_eq!(skipped.exit_code(), 2);
        assert!(skipped.to_string().contains("clocks skip"), "{skipped}");

        let unreadable = parse_instant("tomorrow", &london()).unwrap_err();
        assert_eq!(unreadable.exit_code(), 2);
        assert!(unreadable.to_string().contains("ISO 8601"), "{unreadable}");
    }

    /// Graph takes no year outside these, and a day has to fit on either side.
    #[test]
    fn a_year_graph_cannot_take_is_invalid_input() {
        for value in [
            "+262142-12-31T00:00",
            "-262143-01-01T00:00",
            "+262142-12-31T00:00:00Z",
            "9999-12-31",
            "0001-01-01T00:00:00Z",
        ] {
            let err = resolve_range(Some(value), None, &london(), utc("2026-07-01T12:00:00Z"))
                .expect_err(value);
            assert_eq!(err.exit_code(), 2, "{value}: {err}");
        }
    }

    /// 01:30 happens twice when the clocks go back; the first is the one in summer time.
    #[test]
    fn a_repeated_time_is_its_first_occurrence() {
        assert_eq!(
            parse_instant("2026-10-25T01:30", &london()).unwrap(),
            utc("2026-10-25T00:30:00Z")
        );
    }

    #[test]
    fn the_default_range_is_now_to_the_end_of_the_local_day() {
        let now = utc("2026-07-01T22:30:00Z"); // 23:30 in London
        assert_eq!(
            resolve_range(None, None, &london(), now).unwrap(),
            (now, utc("2026-07-01T23:00:00Z"))
        );
        // The same instant is already the 2nd in Tokyo.
        assert_eq!(
            resolve_range(None, None, &zone("Asia/Tokyo"), now).unwrap(),
            (now, utc("2026-07-02T15:00:00Z"))
        );
        // --from alone runs to the end of that day; --to alone starts now.
        assert_eq!(
            resolve_range(Some("2026-07-03T09:00"), None, &london(), now).unwrap(),
            (utc("2026-07-03T08:00:00Z"), utc("2026-07-03T23:00:00Z"))
        );
        assert_eq!(
            resolve_range(None, Some("2026-07-03"), &london(), now).unwrap(),
            (now, utc("2026-07-02T23:00:00Z"))
        );
    }

    #[test]
    fn a_range_that_does_not_run_forwards_is_invalid_input() {
        let now = utc("2026-07-01T12:00:00Z");
        let empty = resolve_range(
            Some("2026-07-02T09:00:00Z"),
            Some("2026-07-02T09:00:00Z"),
            &TimeZone::UTC,
            now,
        )
        .unwrap_err();
        assert_eq!(empty.exit_code(), 2);
        let err = resolve_range(
            Some("2026-07-02T09:00:00Z"),
            Some("2026-07-01T09:00:00Z"),
            &TimeZone::UTC,
            now,
        )
        .unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("--to"), "{err}");
    }

    #[test]
    fn time_zone_names_are_checked() {
        assert_eq!(parse_tz("Europe/London").unwrap(), london());
        assert_eq!(parse_tz("UTC").unwrap(), TimeZone::UTC);
        assert_eq!(
            tz_name(&parse_tz("europe/london").unwrap()),
            "Europe/London"
        );
        assert_eq!(tz_name(&parse_tz("US/Eastern").unwrap()), "US/Eastern");
        assert!(parse_tz("Etc/Unknown").is_err());
        let err = parse_tz("GMT Standard Time").unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("IANA"), "{err}");
    }

    #[test]
    fn a_zone_the_system_lacks_comes_from_the_bundled_data() {
        let system = TimeZoneDatabase::none();
        let zone = find_zone(&system, "US/Eastern").unwrap();
        assert_eq!(tz_name(&zone), "US/Eastern");
        assert!(find_zone(&system, "GMT Standard Time").is_none());
    }

    /// An event fetched in another zone than UTC still lands on the right instant.
    #[test]
    fn an_event_in_a_named_zone_is_placed_by_that_zone() {
        let mut event = meeting("x", "2026-07-01T09:00:00", "2026-07-01T10:00:00");
        for time in [&mut event.start, &mut event.end] {
            time.as_mut().unwrap().time_zone = Some("Europe/London".into());
        }
        assert_eq!(
            event_span(&event, &TimeZone::UTC).unwrap(),
            (utc("2026-07-01T08:00:00Z"), utc("2026-07-01T09:00:00Z"))
        );
    }
}
