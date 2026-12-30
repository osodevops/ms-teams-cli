# Command reference

This reference is a practical map of the current CLI surface. Run `teams <command> --help` for exact Clap-generated help on the installed binary.

## Global options

```text
teams [OPTIONS] <COMMAND>
```

| Option | Purpose |
| --- | --- |
| `-o, --output json|human|plain` | Force output format. Defaults to human on TTY and JSON when piped. |
| `-q, --quiet` | Suppress non-essential output. |
| `-v, --verbose` | Increase stderr logging. Repeat for debug/trace. |
| `--no-color` | Disable ANSI colors. |
| `--config <path>` | Use an explicit config path. |
| `--profile <name>` | Use a named credential profile. New names: 1-64 of `A-Z a-z 0-9 . _ -`. |
| `--timeout <seconds>` | Override request timeout. |
| `--retry <count>` | Override retry attempts. |
| `--page-size <count>` | Page size for paginated list operations. |
| `--all-pages` | Follow paginated Graph results until complete. |
| `--hold-presence[=BOOL]` | Keep the account's presence Available while Graph commands run, for an account used only through the CLI. Off unless this flag, `TEAMS_CLI_HOLD_PRESENCE` or the profile's `hold_presence` turns it on; `--hold-presence=false` turns it off. |

## Auth

```bash
teams auth login [--device-code] [--client-id ID] [--tenant-id ID] [--scopes SCOPES]
teams auth login --client-credentials --client-id ID --client-secret SECRET --tenant-id ID
teams auth refresh [--scopes SCOPES]
teams auth status
teams auth consent-url [--client-id ID] [--tenant-id ID] [--scopes SCOPES]
teams auth doctor [--client-id ID] [--tenant-id ID]
teams auth list
teams auth switch NAME
teams auth logout [--profile NAME] [--all]
teams auth token [--format bearer|json]
```

Delegated login defaults to the OSO public client app. Client credentials always require explicit customer credentials.

Delegated scopes resolve as `--scopes` (or `TEAMS_CLI_SCOPES`), then the profile's `scopes` config field, then the built-in default scope set. `offline_access` is always ensured. `consent-url` and `doctor` reflect the resolved profile scopes.

`auth refresh` silently redeems the stored refresh token for the resolved scopes — no browser — picking up newly admin-consented permissions. Without an explicit scope override it reuses the stored token's scope, never narrowing the session.

## Users

```bash
teams user me
teams user get USER_ID_OR_UPN
teams user list [--filter ODATA_FILTER]
teams user resolve NAME_OR_EMAIL [--max-chats N]
```

`user resolve` returns user candidates for a display name, email address, UPN,
or object ID. It tries exact user lookup, People API search when `People.Read`
is available (verified back to `/users/{userPrincipalName}` before returning
an object ID), then a bounded shared-chat roster sweep. JSON candidates include
`via` and the output includes a per-stage report so callers can tell which
lookup paths were used. No candidates exits with code 5.

## Config

```bash
teams config init
teams config show
teams config get KEY
teams config set KEY VALUE
teams config path
teams config profiles
```

See [configuration](#configuration-file) for keys.

## Teams

```bash
teams team list
teams team get TEAM_ID
teams team create --name NAME [--description TEXT]
teams team update TEAM_ID [--name NAME] [--description TEXT]
teams team delete TEAM_ID
teams team clone TEAM_ID --name NAME [--parts apps,tabs,settings,channels,members] [--visibility private|public] [--description TEXT]
teams team archive TEAM_ID
teams team unarchive TEAM_ID
teams team members list TEAM_ID
teams team members add TEAM_ID --user-id USER_ID [--role member|owner]
teams team members remove TEAM_ID MEMBER_ID
```

Note: Microsoft Graph `/me/joinedTeams` does not support OData query customization, so `team list` intentionally avoids `$top` for that endpoint.

## Channels

```bash
teams channel list TEAM_ID
teams channel get TEAM_ID CHANNEL_ID
teams channel create TEAM_ID --name NAME [--description TEXT] [--membership-type standard|private|shared]
teams channel create TEAM_ID --name NAME --type private
teams channel update TEAM_ID CHANNEL_ID [--name NAME] [--description TEXT]
teams channel delete TEAM_ID CHANNEL_ID
teams channel members list TEAM_ID CHANNEL_ID
teams channel members add TEAM_ID CHANNEL_ID --user-id USER_ID [--role member|owner]
teams channel members remove TEAM_ID CHANNEL_ID MEMBER_ID
```

## Messages

```bash
teams message send (--team TEAM_ID --channel CHANNEL_ID | --chat CHAT_ID) [--body TEXT | --stdin] [--content-type text|html] [--adaptive-card PATH] [--image PATH]... [--attach PATH]... [--mention USER]... [--subject TEXT] [--quote MESSAGE_ID]...
teams message list (--team TEAM_ID --channel CHANNEL_ID [--message-id ROOT_MESSAGE_ID] | --chat CHAT_ID)
teams message get (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID) [--with-attachments]
teams message attachments list (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID)
teams message attachments download (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID) [--index N] [--dir DIR | --path FILE]
teams message attachments delete (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID) [--index N] --yes
teams message reply --team TEAM_ID --channel CHANNEL_ID --message-id MESSAGE_ID [--body TEXT | --stdin] [--content-type text|html] [--image PATH]... [--attach PATH]... [--mention USER]...
teams message update (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID) (--body TEXT | --stdin) [--content-type text|html] [--mention USER]... [--subject TEXT]
teams message delete (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID) --yes
teams message undelete (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) (MESSAGE_ID | --message MESSAGE_ID)
teams message react (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) --message-id MESSAGE_ID (REACTION | --reaction REACTION)
teams message unreact (--team TEAM_ID --channel CHANNEL_ID [--reply REPLY_ID] | --chat CHAT_ID) --message-id MESSAGE_ID (REACTION | --reaction REACTION)
teams message pin --chat CHAT_ID (MESSAGE_ID | --message MESSAGE_ID)
teams message unpin --chat CHAT_ID (MESSAGE_ID | --message MESSAGE_ID)
```

`--adaptive-card` may be used without `--body`: Graph requires the body to
reference the card, and the CLI writes that reference itself. A card always
sends an HTML body, so a `--content-type text` body is escaped when it is
promoted.


Normal message mutation requires delegated auth. App-only/client-credentials tokens are rejected for these commands.

`message list --team TEAM_ID --channel CHANNEL_ID --message-id ROOT_MESSAGE_ID` lists the replies under that channel thread root. `--page-size` controls the first page and `--all-pages` follows the complete replies collection.

`REACTION` is an emoji character or one of the names the CLI translates for you (`like`, `heart`, `laugh`, `surprised`, `sad`, `angry`, `thumbsup`, `thumbsdown`, `eyes`, `tada`, `rocket`, `fire`). Graph only accepts the emoji character on writes.

`--reply REPLY_ID` on `get`, `update`, `react`, `unreact`, `delete`, `undelete` and `attachments` targets a reply in a channel thread: `MESSAGE_ID` is then the parent post, and the request goes to `.../messages/MESSAGE_ID/replies/REPLY_ID`. It needs `--team` and `--channel`; with `--chat` it is a usage error (exit code 2). A 404 on a reply names both the parent and the reply ID, since Graph does not say which one is missing.

`message get --chat CHAT_ID` reads one chat message (`Chat.ReadWrite` or `ChatMessage.Read`); channel reads need `ChannelMessage.Read.All`.

`message pin` and `unpin` work in chats only. Microsoft Graph has pinned messages on chats but not on channels (the channel route answers 400 "Resource not found for the segment 'pinnedMessages'"), so `--team`/`--channel` is refused with exit code 2 before anything is sent. In a chat the pinned-message ID is the message ID, so `unpin` takes the message ID, the same one `pin` was given; `--pinned-message-id` remains an alias of `--message`. Pinning a pinned message again succeeds without effect. Unpinning a message that is not pinned is a not-found error (exit code 5) naming the message and chat. Pinning needs `ChatMessage.Send`, unpinning `Chat.ReadWrite`, both in the default scopes.

`message update` edits your own message in place (Graph lets a delegated caller change any property except `policyViolation`); `--stdin` reads the new body from standard input. Channel edits (posts and replies) need the `ChannelMessage.ReadWrite` delegated scope, chat edits need `Chat.ReadWrite`. A 403 on a channel edit names the missing scope, as `message delete` does. Graph returns no content on success, so the command reads the message back and prints it; if that read fails the edit has still been applied and the output is `{"id": ..., "updated": true, "readBackError": ...}`.

`--image` sends a picture the way pasting a screenshot does — the bytes travel inside the message itself (a Graph "hosted content"), so it needs no scopes beyond sending messages. `--attach` uploads the file to real storage first (your OneDrive's `Microsoft Teams Chat Files` for chats, the team's SharePoint library for channels) and links it from the message; that upload needs `Files.ReadWrite` (chats) or `Files.ReadWrite.All` (channels). For chats, the CLI attempts to grant the other members read access with the drive item's `invite` action (no notification email). Recipient discovery also needs `User.Read` and a chat-member read scope such as `Chat.ReadBasic`. Object IDs are used only when the roster confirms the sender and recipient share a tenant; foreign or unknown tenants use email. Lookup failures, members without a usable address, and grant failures warn on stderr with manual-sharing guidance; lookup or sharing failures do not stop upload/send. Both flags repeat for multiple files, and `--body` becomes optional when either is present. Inline images are capped at 3MB each; attachments use Graph's 250MB simple-upload limit.

`--mention USER` tags a person as a real Teams @mention (the kind that pings them) in chat sends, channel sends, channel replies, and edits (`message update`). It is repeatable, and `USER` may be an Entra object ID or a UPN — the CLI resolves the display name through Microsoft Graph. A mention needs an HTML body plus a synchronized `mentions` array; the CLI builds both for you: a plain-text body is safely converted to HTML (escaped, line breaks preserved as `<br>`) and the `<at>` elements are placed in your body. A mention by itself counts as a body for `send` and `reply`, so `--mention USER` without `--body` works there. Raw `<at>` markup typed directly into an HTML body is rejected with exit code 2 before anything is sent, because Graph does not turn it into a real mention.

By default the `<at>` elements are prepended to your body in flag order. To put a mention where it belongs in the sentence, write `{@N}` in the body, where `N` is the 0-based position of the `--mention` flag: `--mention sophie@contoso.com --body "Hey {@0}, could you review this?"` sends `Hey <at id="0">Sophie Daniels</at>, could you review this?`. `{@}` stands for `{@0}` when there is exactly one `--mention`. Tokens work in text bodies (escaped and promoted to HTML first) and HTML bodies alike. A mention may be placed more than once; each occurrence gets its own `<at id>` and `mentions` entry, numbered in order of appearance. Once a body uses tokens, every person must be placed: a token past the last `--mention`, a `--mention` with no token, `{@}` with several mentions, or a token with no `--mention` at all is rejected with exit code 2 before anything is sent. `{@N}` always counts flags, so two flags that resolve to the same person (a UPN and an object ID, say) are one person, and placing either places them. To send the literal text `{@0}`, double the braces: `{{@0}}` (and `{{@}}`). Tokens are read in every body, with or without `--mention`; text with no `{@N}` or `{@}` in it is sent as before. Tokens are replaced wherever they stand in an HTML body, including inside attributes.

`message update` keeps a channel root post's subject and any message's importance. Graph's PATCH resets both when the request leaves them out: the subject to none, `high` importance to `normal`, and an `urgent` message refuses the edit with 403. So the CLI reads the message first and sends them back. `--subject TEXT` replaces the subject and `--subject ""` removes it (sent as `null`). `--subject` with `--chat` or `--reply` is a usage error (exit code 2), since chat messages and replies have no subject. Reading a chat message needs no scope beyond the default; reading a channel message (a post or a reply) needs `ChannelMessage.Read.All`. Without it, an edit of a root post that has no `--subject` would clear the subject, so it stops with `PERMISSION_DENIED` (exit code 4) and sends nothing; pass `--subject` to edit without the read. A reply, or a root post given `--subject`, is edited without the read and its importance is not kept.

`message update --mention USER` re-sends the body and the `mentions` array together in the PATCH, as Graph requires, so an edit can add a mention or keep one the message already had. The edit replaces the whole body: pass `--mention` again for every mention that should survive.

```bash
# Tag someone in a chat
teams message send --chat 19:abc@thread.v2 \
  --mention sophie@example.com --body "Please review and send the drafts."

# Tag two people in a channel post (repeat --mention)
teams message send --team TEAM_ID --channel CHANNEL_ID \
  --mention <object-id-1> --mention <object-id-2> --body "Deploy is going out now."

# Tag someone in a channel reply
teams message reply --team TEAM_ID --channel CHANNEL_ID --message-id ROOT_MESSAGE_ID \
  --mention sophie@example.com --body "I have picked this up."

# Place the mention inside the sentence
teams message send --chat 19:abc@thread.v2 \
  --mention sophie@example.com --body "Hey {@0}, could you review this?"

# Edit a message and keep its mention
teams message update --chat 19:abc@thread.v2 MESSAGE_ID \
  --mention sophie@example.com --body "Hey {@0}, could you review this today?"
```

`--subject TEXT` sets the subject line on a channel root message — the bold title Teams renders above the body, the same field the client offers behind "Add a subject". Channel sends only: chat messages have no subject, so `--subject` with `--chat` (or without `--channel`) is rejected with exit code 2 before anything is sent. The stored subject comes back on `message list` and `message get`. Human lists include a Subject column. Plain lists collect columns across all messages, so a titled message keeps its subject even when the first message is untitled; missing values are blank. JSON omits absent subjects.

```bash
# Post a channel message with a subject line
teams message send --team TEAM_ID --channel CHANNEL_ID \
  --subject "Release plan" --body "Details inside."
```

`message delete` soft-deletes your own message through the Graph `softDelete` action (Graph does not support the DELETE verb on messages); `message undelete` reverses it with `undoSoftDelete`. Both are delegated-only. Chat targets need `Chat.ReadWrite`; channel posts and replies need the `ChannelMessage.ReadWrite` delegated scope, which the default login does not request and which requires admin consent (`teams auth consent-url --scopes ...`). Deletion must be confirmed with `--yes`: without it the command exits with code 2 and sends nothing. Graph returns no content on success, and answers 204 again for a message that is already deleted, so each command reads the message back and prints it: a deleted message has `deletedDateTime` set and an empty body, a restored one has it cleared. If the read-back fails the change has still been applied and the output is `{"id": ..., "deleted": true, "readBackError": ...}` (or `"restored"`).

`--quote MESSAGE_ID` sends a quote-reply in a chat, as the Teams client's Reply does: the quoted message renders as a card above the new text. It uses Graph's `replyWithQuote` action (delegated `ChatMessage.Send`), which reads the quoted message and builds the card and its preview itself. Repeat `--quote` to quote several messages of the same chat in one reply; Graph accepts up to 5. The reply is sent as HTML, since the action reads the body as HTML whatever its content type, so plain text is escaped first. An ID that is not a message in the chat is reported as `NOT_FOUND` (exit code 5). Chats only; `--quote` without `--chat`, or alongside `--team`/`--channel`, is a usage error (exit code 2).

```bash
# Quote-reply to a chat message
teams message send --chat CHAT_ID --quote MESSAGE_ID --body "Yes, that works."
```

`message attachments` unifies the two ways Teams stores message media: inline images pasted into the compose box (Graph "hosted contents") and files attached via SharePoint/OneDrive (`reference` attachments). `list` returns an indexed inventory; `download` fetches everything downloadable by default, or one item with `--index` (add `--path FILE` for an exact destination, or `--path -` to stream to stdout). Inline images and code snippets need no scopes beyond message reads; file attachments additionally require the `Files.Read.All` delegated scope. `message get --with-attachments` embeds the same inventory under `attachment_items` in the message output.

`message attachments delete` removes files you attached (`message send --attach`) from your OneDrive. Each selected `reference` item is resolved through Graph's `/shares/{token}/driveItem` and deleted only when it is a file in your own drive (`/me/drive`); inline images, code snippets, cards, files shared by others and channel files are skipped with a `reason`, and so is a file Graph cannot find or let you see. Without `--index` every item is considered; `--index N` uses the numbering of `attachments list`. Output lists `{index, name, deleted, reason?}` per item; a file already gone counts as deleted (`reason: "already deleted"`). A Graph failure on a delete is an error, naming items deleted before it. Needs `Files.ReadWrite`, and `--yes` (without it the command exits with code 2 and sends nothing). The message itself is not changed: its file card remains, now pointing at a missing file. Use `message delete` to remove the message.

## Chats

```bash
teams chat list [--order-by activity]
teams chat get CHAT_ID
teams chat create [--chat-type group|oneOnOne] [--type group|oneOnOne] [--topic TOPIC] [--members USER_ID[:owner|guest],USER_ID[:owner|guest]]
teams chat update CHAT_ID --topic TOPIC
teams chat hide CHAT_ID --user-id USER_ID
teams chat unhide CHAT_ID --user-id USER_ID
teams chat members list CHAT_ID
teams chat members add CHAT_ID --user-id USER_ID [--role member|owner] [--history all|none|TIMESTAMP]
teams chat members remove CHAT_ID MEMBER_ID
```

`chat members add` shares no earlier messages with the new member unless `--history` is given: `all` shares the whole history, and an RFC 3339 timestamp such as `2026-11-01T00:00:00Z` shares messages from that time on. `none` is the default. Group chats only.

`chat list --order-by activity` lists the chats with the newest message first and includes that message's preview on each row as `lastMessagePreview` (id, `createdDateTime`, `messageType`, `isDeleted`, `body`, `from`, and `eventDetail` when the newest message is a system event), so one page says which chats have something new. The default listing carries no such signal: Graph's order is not by activity, and `lastUpdatedDateTime` moves on renames and membership changes rather than messages. Graph orders `/me/chats` by `lastMessagePreview/createdDateTime` only, descending only, and returns the preview only when it is expanded, which is why the one flag does both.

When creating a chat, members default to the `owner` role. Azure AD guest users must be marked with a `:guest` suffix (e.g. `--members <your-id>,<guest-id>:guest`) or Microsoft Graph rejects the request.

Some meeting chats can appear in `chat list` but reject message reads if the signed-in user is no longer in the meeting roster. Treat that as a per-chat skip, not as proof that auth is broken.

## Presence

```bash
teams presence get
teams presence get --user USER_ID
teams presence get --users USER_ID,USER_ID
teams presence get-batch --user-ids USER_ID,USER_ID
teams presence set --availability AVAILABILITY --activity ACTIVITY [--expiration PT5M..PT4H]
teams presence set-preferred --availability Available|Busy|DoNotDisturb|BeRightBack|Away|Offline [--expiration WHOLE_UNIT_ISO8601_DURATION]
teams presence status --message TEXT [--expiry ISO8601_DATETIME]
teams presence clear
teams presence clear-preferred
```

With `--hold-presence`, `TEAMS_CLI_HOLD_PRESENCE=true` or a profile's `hold_presence = true`, every Graph command outside `auth`, `config`, `completions`, `listen` and `presence` sets the CLI's presence session to Available, expiring after one hour, at most once every four minutes per profile. Graph fades it to Away within ten minutes of the last command. A failure only warns. `presence set` sessions are left alone until they expire. It is off by default, because an Available session outranks an idle Teams client's Away and would show a person as Available while a script polls through their account.

## Search

```bash
teams search messages QUERY [--top COUNT]
teams search messages --query QUERY [--top COUNT]
teams search users QUERY [--top COUNT]
teams search users --query QUERY [--top COUNT]
teams search teams QUERY
teams search teams --query QUERY
```

## Tags

```bash
teams tag list TEAM_ID
teams tag get TEAM_ID TAG_ID
teams tag create TEAM_ID --name NAME [--members USER_ID,USER_ID]
teams tag update TEAM_ID TAG_ID --name NAME
teams tag delete TEAM_ID TAG_ID
teams tag add-member TEAM_ID TAG_ID --user USER_ID
teams tag remove-member TEAM_ID TAG_ID --user USER_ID
```

## Meetings

```bash
teams meeting list
teams meeting get MEETING_ID
teams meeting create --subject SUBJECT [--start ISO8601] [--end ISO8601] [--allowed-presenters VALUE]
teams meeting update MEETING_ID [--subject SUBJECT] [--start ISO8601] [--end ISO8601] [--allowed-presenters VALUE]
teams meeting delete MEETING_ID
teams meeting join-url MEETING_ID
teams meeting attendance MEETING_ID [--report-id REPORT_ID]
```

## Calendar

```bash
teams calendar list [--from ISO8601] [--to ISO8601] [--tz IANA_NAME] [--response accepted|tentative|organizer|declined|none]... [--show-as busy|tentative|free|oof|workingElsewhere]... [--include-cancelled]
teams calendar get EVENT_ID [--tz IANA_NAME]
teams calendar free [--from ISO8601] [--to ISO8601] [--tz IANA_NAME] --duration MINUTES [--ignore-tentative]
teams calendar busy [--from ISO8601] [--to ISO8601] [--tz IANA_NAME] [--ignore-tentative]
```

Read-only. All four need the delegated permission `Calendars.Read`, which is not in the default login scopes: add it with `teams auth login --scopes "... Calendars.Read"`. If Graph refuses the read (403), the command exits 4; when the token lacks the scope, a hint names it and says how to get it.

`list` reads Graph's `/me/calendarView`, which expands recurring meetings into their occurrences, ordered by start. The range defaults to now until the end of today in the `--tz` zone, which defaults to the system time zone. A time without an offset is read in that zone. `--response` and `--show-as` are repeatable. Every event in the range is returned, whatever `--page-size` is. Cancelled events are left out unless `--include-cancelled` is given.

`free` lists the gaps of at least `--duration` minutes and `busy` the merged busy intervals with their events. Events you organize, accepted or tentatively accepted block unless they are cancelled or shown as free or working elsewhere; `--ignore-tentative` drops the tentative ones. Both read every page of the range and apply no working hours.

## Notifications

```bash
teams notify send (--user USER_ID | --users USER_ID,USER_ID) --topic TEXT --activity-type TYPE --preview TEXT
teams notify send-to-team TEAM_ID --topic TEXT --activity-type TYPE --preview TEXT [--recipient-user USER_ID]
teams notify send-to-chat CHAT_ID --topic TEXT --activity-type TYPE --preview TEXT [--recipient-user USER_ID]
```

Activity type must match the Teams app manifest activity definitions.

## Apps and tabs

```bash
teams app list TEAM_ID
teams app install TEAM_ID --app-id CATALOG_APP_ID
teams app uninstall TEAM_ID --app-id INSTALLATION_ID
teams tab list TEAM_ID CHANNEL_ID
teams tab create TEAM_ID CHANNEL_ID --app-id APP_ID --name NAME --content-url URL
teams tab delete TEAM_ID CHANNEL_ID --tab-id TAB_ID
```

## Files

```bash
teams file list --team TEAM_ID --channel CHANNEL_ID
teams file get --team TEAM_ID --channel CHANNEL_ID --file-id FILE_ID
teams file upload --team TEAM_ID --channel CHANNEL_ID --file PATH [--name NAME]
teams file upload --team TEAM_ID --channel CHANNEL_ID --stdin --name NAME
teams file download --team TEAM_ID --channel CHANNEL_ID --file-id FILE_ID [--path PATH]
teams file delete --team TEAM_ID --channel CHANNEL_ID --file-id FILE_ID
teams file share --team TEAM_ID --channel CHANNEL_ID --file-id FILE_ID [--link-type view|edit|embed] [--scope anonymous|organization]
```

If `file download` runs without `--path`, raw bytes go to stdout. Use `--path` in scripts unless stdout is intentionally the file sink.

## Subscriptions and listener

```bash
teams subscribe create --resource RESOURCE --change-type created,updated,deleted --webhook-url URL [--expiration ISO8601] [--client-state STATE] [--lifecycle-url URL]
teams subscribe list
teams subscribe renew SUBSCRIPTION_ID [--expiration ISO8601]
teams subscribe delete SUBSCRIPTION_ID
teams listen [--port PORT] [--bind ADDR] [--client-state SECRET]
```

Microsoft Graph requires an HTTPS notification URL. `teams listen` is a local HTTP listener for testing behind a tunnel or reverse proxy. It binds `127.0.0.1` unless `--bind` says otherwise. With `--client-state` (or `TEAMS_CLI_CLIENT_STATE`), notifications without that `clientState` are dropped. Output lines omit `clientState` and add `kind` (`change` or `lifecycle`). For relays and status codes, see "Running behind a relay" in the README.

## Completions

```bash
teams completions bash
teams completions zsh
teams completions fish
teams completions powershell
```

## Configuration file

Default paths:

```text
Linux:   ~/.config/teams-cli/config.toml
macOS:   ~/Library/Application Support/teams-cli/config.toml
Windows: %APPDATA%\teams-cli\config.toml
```

Example:

```toml
[default]
profile = "prod"
output = "json"
page_size = 50
timeout = 30
retry = 3
color = true

[output]
format = "auto"
color = true
page_size = 50

[network]
timeout = 30
max_retries = 3
retry_backoff_base = 2

[profiles.prod]
tenant_id = "00000000-0000-0000-0000-000000000000"
auth_flow = "device-code"

[profiles.locked-down]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
auth_flow = "device-code"
```

## Exit codes

| Code | Meaning | Script action |
| --- | --- | --- |
| 0 | Success | Parse stdout. |
| 1 | General error, or unauthenticated `auth status` | Inspect JSON error or status payload. |
| 2 | Invalid arguments or input | Fix command syntax or data. |
| 3 | Authentication error or token expired | Re-run `teams auth login`. |
| 4 | Permission denied | Check Graph permissions, membership, admin consent. |
| 5 | Resource not found | Re-discover IDs. |
| 6 | Rate limited | Back off and retry later. |
| 7 | Network error or timeout | Retry with backoff. |
| 8 | Server error | Retry with backoff. |
| 10 | Config or keyring error | Check config path, TOML, OS credential store. |
