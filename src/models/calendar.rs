use serde::{Deserialize, Serialize};

/// Graph `dateTimeTimeZone`: a wall-clock time and the zone it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateTimeTimeZone {
    /// `2026-12-22T09:00:00.0000000`: no offset; `time_zone` says where.
    pub date_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailAddress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// Graph `recipient`, used for an event's organizer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_address: Option<EmailAddress>,
}

/// How someone answered an invitation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseStatus {
    /// `none`, `organizer`, `tentativelyAccepted`, `accepted`, `declined` or `notResponded`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attendee {
    /// `required`, `optional` or `resource`.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub attendee_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ResponseStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_address: Option<EmailAddress>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventLocation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineMeetingInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_url: Option<String>,
}

/// Microsoft Graph calendar event, limited to the fields the CLI asks for.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<DateTimeTimeZone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<DateTimeTimeZone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_all_day: Option<bool>,
    /// `free`, `tentative`, `busy`, `oof`, `workingElsewhere` or `unknown`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_as: Option<String>,
    /// The signed-in user's own answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_status: Option<ResponseStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_cancelled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_organizer: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_online_meeting: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online_meeting: Option<OnlineMeetingInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organizer: Option<Recipient>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<EventLocation>,
    /// `singleInstance`, `occurrence`, `exception` or `seriesMaster`.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_master_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensitivity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_preview: Option<String>,
    /// Only `calendar get` asks for attendees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<Attendee>>,
}

impl Event {
    /// The signed-in user's answer, `none` when Graph sent no answer.
    pub fn response(&self) -> &str {
        self.response_status
            .as_ref()
            .and_then(|status| status.response.as_deref())
            .unwrap_or("none")
    }

    /// Whether the signed-in user organizes the event. Graph can say so in either field: an
    /// appointment with no attendees has no invitation to answer.
    pub fn organized(&self) -> bool {
        self.is_organizer.unwrap_or(false) || self.response().eq_ignore_ascii_case("organizer")
    }

    pub fn cancelled(&self) -> bool {
        self.is_cancelled.unwrap_or(false)
    }

    pub fn all_day(&self) -> bool {
        self.is_all_day.unwrap_or(false)
    }
}

/// A gap that `calendar free` found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeSlot {
    /// RFC 3339, with the offset of the requested time zone.
    pub start: String,
    pub end: String,
    pub duration_minutes: i64,
}

/// A stretch of `calendar busy` with no gap in it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyInterval {
    /// RFC 3339, with the offset of the requested time zone. Clipped to the range asked for.
    pub start: String,
    pub end: String,
    pub duration_minutes: i64,
    /// The events that make up the interval, by start time.
    pub events: Vec<BusyEvent>,
}

/// An event behind a busy interval, with its own unclipped times.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyEvent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub start: String,
    pub end: String,
    pub is_all_day: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_as: Option<String>,
    pub response: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape verified against Graph with a delegated `Calendars.Read` token.
    #[test]
    fn event_keeps_the_fields_a_scheduler_reads() {
        let event: Event = serde_json::from_value(serde_json::json!({
            "@odata.etag": "W/\"x\"",
            "id": "AAMk=",
            "subject": "Standup",
            "start": { "dateTime": "2026-12-22T09:00:00.0000000", "timeZone": "Europe/London" },
            "end": { "dateTime": "2026-12-22T09:15:00.0000000", "timeZone": "Europe/London" },
            "isAllDay": false,
            "showAs": "busy",
            "responseStatus": { "response": "accepted", "time": "2026-12-01T10:00:00Z" },
            "isCancelled": false,
            "isOnlineMeeting": true,
            "onlineMeeting": { "joinUrl": "https://teams.microsoft.com/l/meetup-join/x" },
            "organizer": { "emailAddress": { "name": "Ada", "address": "ada@example.com" } },
            "location": { "displayName": "Microsoft Teams Meeting", "locationType": "default" },
            "type": "occurrence"
        }))
        .unwrap();

        assert_eq!(event.response(), "accepted");
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["responseStatus"]["response"], "accepted");
        assert_eq!(
            json["onlineMeeting"]["joinUrl"],
            "https://teams.microsoft.com/l/meetup-join/x"
        );
        assert_eq!(
            json["organizer"]["emailAddress"]["address"],
            "ada@example.com"
        );
        assert_eq!(json["location"]["displayName"], "Microsoft Teams Meeting");
        assert_eq!(json["start"]["timeZone"], "Europe/London");
        assert_eq!(json["type"], "occurrence");
        assert!(json.get("attendees").is_none());
    }

    /// A non-Teams event has `"onlineMeeting": null`, and an event with no invitation has no
    /// answer at all.
    #[test]
    fn event_accepts_nulls_and_missing_fields() {
        let event: Event = serde_json::from_value(serde_json::json!({
            "id": "1",
            "onlineMeeting": null,
            "responseStatus": { "response": null }
        }))
        .unwrap();
        assert_eq!(event.response(), "none");
        assert!(!event.cancelled());
        assert!(!event.all_day());
    }
}
