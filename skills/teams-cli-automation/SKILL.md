---
name: teams-cli-automation
description: "Automate Microsoft Teams with the teams CLI: read or set presence and status messages, create and manage online meetings and attendance reports, read the calendar and find free time, send activity notifications, subscribe to Graph change notifications, run the local webhook listener, or poll for new messages. Use when asked to set my Teams status, check if someone is available, schedule a Teams meeting, get a meeting join link, see what meetings I have today, find when I am free, notify a user, watch a channel for new messages, or create a webhook subscription."
---

# Teams CLI Automation

Presence, meetings, calendar, notifications and event watching.

## Before you start

```bash
teams auth status --output json
```

Exit 1 or 3 means you are not signed in: use `teams-cli-setup`. Always pass `--output json` when parsing. Exit 4 means a missing scope or consent. Exit 6 means back off.

## Presence

```bash
teams presence get --output json
teams presence get --user <user-id> --output json
teams presence get-batch --user-ids <user-id>,<user-id> --output json
teams presence set --availability Busy --activity InACall --expiration PT1H
teams presence set-preferred --availability DoNotDisturb --expiration PT2H
teams presence status --message "Back at 14:00" --expiry 2026-01-01T14:00:00Z
teams presence clear
teams presence clear-preferred
```

For an account used only through the CLI, `--hold-presence` (or `TEAMS_CLI_HOLD_PRESENCE=true`, or `hold_presence = true` in its profile) keeps it Available while Graph commands run; it fades to Away within ten minutes of the last one and goes Offline within the hour. It is off by default. Do not turn it on for a person's own account: it would show them as Available while you work in their absence. `teams presence clear` ends a session already sent.

- `set` needs a valid pair: `--availability` and `--activity` (for example `Available` + `Available`, `Busy` + `InACall`). Expiration is `PT5M` to `PT4H`.
- `set-preferred` overrides every session until it expires. Always set an expiration and tell the user to `clear-preferred` afterwards.
- Read presence for other people only when the user asked for it.

## Meetings

```bash
teams meeting list --output json
teams meeting get <meeting-id> --output json
teams meeting create --subject "Sprint review" --start 2026-01-01T10:00:00Z --end 2026-01-01T10:30:00Z
teams meeting update <meeting-id> --subject "Sprint review (moved)" --start 2026-01-01T11:00:00Z --end 2026-01-01T11:30:00Z
teams meeting join-url <meeting-id> --output json
teams meeting attendance <meeting-id> --output json
teams meeting attendance <meeting-id> --report-id <report-id> --output json
teams meeting delete <meeting-id>
```

- Times are ISO 8601 with an explicit offset or `Z`. Ask for the time zone if the user gave none.
- `meeting list` only shows meetings you created.
- `attendance` lists reports. Pass `--report-id` for the individual records.
- `meeting delete` removes the meeting and its join link for every participant: confirm the subject and id with the user first.

## Calendar and free time

Read-only. `meeting list` shows only meetings you created; use `calendar` for what is in the diary.

```bash
teams calendar list --tz Europe/London --output json
teams calendar list --from 2026-01-05 --to 2026-01-10 --tz Europe/London --output json
teams calendar list --from 2026-01-05T09:00 --to 2026-01-05T17:30 --tz Europe/London --response accepted --response organizer --show-as busy --output json
teams calendar get <event-id> --tz Europe/London --output json
teams calendar free --from 2026-01-05T09:00 --to 2026-01-05T17:30 --tz Europe/London --duration 30 --output json
teams calendar free --from 2026-01-05T09:00 --to 2026-01-05T17:30 --tz Europe/London --duration 60 --ignore-tentative --output json
teams calendar busy --from 2026-01-05T09:00 --to 2026-01-05T17:30 --tz Europe/London --output json
```

- Needs the `Calendars.Read` scope, which is not in the default login. Exit code 4 with a hint naming `Calendars.Read` means the token lacks the scope, or the CLI cannot tell. Pass on what the hint says to do. A login command in it names their profile. It keeps the scopes they already have, unless the hint says those are not known: then ask which others they use and add them. Add `--config` if you passed it. Do not retry.
- Always pass `--tz` with the user's IANA zone (ask if unknown). Times without an offset are read in that zone; a bare date is the start of that day. No `--from` means now, no `--to` means the end of that day.
- `list` returns Graph events: `start.dateTime` and `end.dateTime` are wall-clock times in `--tz`, with no offset. An all-day event ends at the midnight after its last day. In the hour that repeats when the clocks go back, use `--tz UTC` to tell the two passes apart. `free` and `busy` return RFC 3339 times with the offset.
- `--response` (`accepted`, `tentative`, `organizer`, `declined`, `none`) and `--show-as` (`busy`, `tentative`, `free`, `oof`, `workingElsewhere`) repeat. `list` always returns every match in the range.
- `free` gives gaps of at least `--duration` minutes as `data[].start`, `end`, `durationMinutes`. It counts the whole range, nights included: pass the working hours as `--from` and `--to`, one day at a time.
- Accepted, organized and tentatively accepted events block unless cancelled or shown as free or working elsewhere. Unanswered and declined invitations do not block: check `calendar list --response none` before promising a slot. `--ignore-tentative` treats tentative events as free time.
- Calendar subjects, attendees and `bodyPreview` are private: quote only what the task needs.

## Activity notifications

```bash
teams notify send --user <user-id> --topic "Deploy" --activity-type <activity-type> --preview "Deploy finished"
teams notify send-to-team <team-id> --topic "Deploy" --activity-type <activity-type> --preview "Deploy finished"
teams notify send-to-chat <chat-id> --topic "Deploy" --activity-type <activity-type> --preview "Deploy finished" --recipient-user <user-id>
```

`--activity-type` must match an activity declared in the manifest of a Teams app installed for the recipient. Without one the call fails. A notification is not a chat message: use `teams-cli-messaging` to post text.

## Change notifications

Graph pushes events to a public HTTPS URL. `teams listen` is plain HTTP bound to `127.0.0.1`, so put an HTTPS tunnel or reverse proxy in front of it. Pass `--bind 0.0.0.0` only when the proxy runs on another host.

```bash
export TEAMS_CLI_CLIENT_STATE="$(openssl rand -hex 16)"
teams listen --port 8080
teams subscribe create --resource <resource-path> --change-type created --webhook-url <https-url>/webhook --lifecycle-url <https-url>/lifecycle --expiration 2026-01-01T12:00:00Z --client-state "$TEAMS_CLI_CLIENT_STATE"
teams subscribe list --output json
teams subscribe renew <subscription-id> --expiration 2026-01-02T12:00:00Z
teams subscribe delete <subscription-id>
```

- `listen` prints each notification as one JSON object per line (NDJSON), without `clientState`. Read it line by line, and keep other output off that stream. `kind` is `change`, or `lifecycle` for a `lifecycleEvent`.
- Give `listen` (through `TEAMS_CLI_CLIENT_STATE`, which stays out of process listings) the same secret as `subscribe create --client-state`. It drops notifications without it; without a secret, anyone who reaches the port can inject lines.
- Graph validates the webhook URL and the lifecycle URL when you create the subscription, so start `listen` and the tunnel first. `listen` answers on `/`, `/webhook` and `/lifecycle`.
- Teams chat and channel message subscriptions last up to three days, presence up to one hour; Graph raises anything under 45 minutes to 45. Over one hour, a Teams subscription needs `--lifecycle-url`. Without `--expiration` it lasts one hour. Renew before `expirationDateTime`.
- Lifecycle events: on `reauthorizationRequired`, run `subscribe renew`; on `subscriptionRemoved`, create the subscription again; on `missed`, catch up with `message list`.
- Message resources need extra permissions, and some need admin consent. See `teams subscribe --help` and the Graph docs.
- Delete subscriptions you created when done. `subscribe delete` stops delivery: confirm the id and its `resource` from `subscribe list` with the user first. There is no `subscribe get`.

## Polling instead

When no HTTPS endpoint is possible, poll and diff by message id.

```bash
teams message list --chat <chat-id> --output json
teams message list --team <team-id> --channel <channel-id> --page-size 20 --output json
```

1. Store the ids already seen (a file or state store you own).
2. Poll every 30 to 60 seconds or more. On exit 6, double the wait.
3. Process ids not seen. Follow `metadata.has_more` or add `--all-pages` for the first full pass only.
4. Do not poll many chats in parallel.

## Related skills

- `teams-cli-setup`: install, sign in, exit codes, output contract.
- `teams-cli-messaging`: read, send and reply in chats and channels.
- `teams-cli-admin`: teams, channels, tags, apps and tabs.
