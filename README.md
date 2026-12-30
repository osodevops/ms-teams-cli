# teams — Microsoft Teams CLI for AI Agents and Developers (Rust)

A fast, single-binary CLI that gives AI agents and automation full access to [Microsoft Teams](https://teams.microsoft.com) via the Microsoft Graph API.

Every command returns structured JSON with deterministic exit codes — designed from the ground up for autonomous agents (Claude, GPT, custom LLM agents), CI/CD pipelines, and developer scripts. Not a chatbot framework. A tool that agents wield.

[![CI](https://github.com/osodevops/ms-teams-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/osodevops/ms-teams-cli/actions/workflows/ci.yml)
[![Release](https://github.com/osodevops/ms-teams-cli/actions/workflows/release.yml/badge.svg)](https://github.com/osodevops/ms-teams-cli/releases)
[![Latest Release](https://img.shields.io/github/v/release/osodevops/ms-teams-cli)](https://github.com/osodevops/ms-teams-cli/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Sponsor](https://img.shields.io/badge/Sponsor-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/osodevops)

Website: [msteamscli.com](http://msteamscli.com/)

## Why This Exists

AI agents need to operate in Microsoft Teams — reading messages, posting updates, managing channels, reacting to events — but there is no comprehensive CLI for Teams. Existing MCP servers cover only a fraction of the Graph API. Bot Framework SDKs assume a conversational UI inside Teams, not an external agent calling in.

**teams-cli** fills this gap: a complete, headless, machine-readable interface to Teams that any agent can call as a subprocess.

## Sponsorship

teams-cli is free and open source. If your company relies on it, please consider [sponsoring it through GitHub Sponsors](https://github.com/sponsors/osodevops). Sponsorship pays for maintaining the GitHub Actions pipelines that test every change on Linux, macOS and Windows and build each release for five platforms, Homebrew and Scoop. It also pays for keeping up with Microsoft Graph API changes, security fixes and documentation.

## Agent Integration Contract

Every command, when piped or called programmatically, returns a **JSON envelope**:

```json
{
  "success": true,
  "data": { "id": "...", "displayName": "Engineering", "..." : "..." },
  "metadata": {
    "request_id": "550e8400-e29b-41d4-a716-446655440000",
    "timestamp": "2026-03-15T00:00:00Z",
    "duration_ms": 123
  }
}
```

Paged list results add `metadata.has_more` (more pages exist) and, when true, `metadata.next_link` (Graph's `@odata.nextLink`). With `--all-pages`, `has_more` is false. Human and plain output note truncation on stderr.

On failure:

```json
{
  "success": false,
  "error": {
    "code": "AUTH_TOKEN_EXPIRED",
    "message": "Access token has expired. Run `teams auth login` to re-authenticate."
  }
}
```

**Exit codes** map directly to error categories — agents can branch on `$?` without parsing:

| Code | Meaning | Agent Action |
|------|---------|--------------|
| 0 | Success | Parse `.data` from stdout |
| 1 | General error | Log and investigate |
| 2 | Invalid arguments | Fix command syntax |
| 3 | Authentication error | Re-authenticate |
| 4 | Permission denied (403) | Escalate or skip |
| 5 | Resource not found (404) | Handle missing resource |
| 6 | Rate limited (429) | Back off and retry |
| 7 | Network error / timeout | Retry with backoff |
| 8 | Server error (5xx) | Retry with backoff |
| 10 | Configuration error | Check config/env vars |

A closed stdout pipe (e.g. `teams team list | head -1`) is treated as normal early termination: exit 0, nothing on stderr. Errors that occur while the pipe is already closed still return their real exit code.

**Output auto-detection**: When stdout is a TTY, output defaults to human-readable tables. When piped (which is how agents call it), output defaults to JSON. Override with `--output json|human|plain`.

## Install

```bash
# Homebrew (macOS/Linux)
brew install osodevops/tap/teams-cli

# Scoop (Windows)
scoop bucket add osodevops https://github.com/osodevops/scoop-bucket
scoop install teams

# Pre-built binaries — download from GitHub Releases
# https://github.com/osodevops/ms-teams-cli/releases

# From source
cargo install --git https://github.com/osodevops/ms-teams-cli
```

## Agent Skills

Install the agent skills so Claude, Codex and other AI agents know how to drive `teams`: sign-in and output contract, messaging, team administration, and automation.

```bash
npx skills add osodevops/ms-teams-cli
npx skills add osodevops/ms-teams-cli --skill teams-cli-messaging
```

| Skill | Use it for |
|-------|------------|
| `teams-cli-setup` | Install, sign in, profiles, CI auth, JSON envelope and exit codes |
| `teams-cli-messaging` | Read, send and reply in chats and channels, attachments, files |
| `teams-cli-admin` | Teams, channels, members, tags, apps and tabs |
| `teams-cli-automation` | Presence, meetings, calendar and free time, notifications, webhooks and polling |

## Documentation

- [Project website](http://msteamscli.com/)
- [Docs index](docs/README.md)
- [Quickstarts](docs/quickstarts/README.md)
- [Authentication guide](docs/auth.md)
- [Command reference](docs/command-reference.md)
- [Examples](docs/examples.md)
- [Use cases](docs/use-cases.md)
- [FAQ](docs/faq.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Release readiness](docs/release-readiness.md)
- Man pages: `docs/man/teams.1`, `docs/man/teams-config.5`, `docs/man/teams-auth.7`, `docs/man/teams-agent-contract.7`, `docs/man/teams-examples.7`

## Quickstart

```bash
# 1. Sign in with the built-in OSO public client app
teams auth login --device-code

# 2. Check auth, tenant, token type, and consent URL
teams auth doctor --output json

# 3. Read Teams context
teams user me --output json
teams chat list --page-size 10 --output json
teams team list --output json

# 4. Send only to a known safe test chat or channel
teams message send --chat <chat-id> --body "teams-cli smoke test" --output json
```

Use a dedicated test target for first writes. Do not test against client or production chats.

## Commercial Microsoft Setup

The CLI has OSO's multi-tenant delegated public client app baked in:

```text
Client ID: fba1b5d0-fdd0-4fe2-9729-9ccdc38f9595
Default authority: organizations
Loopback redirect URI: http://localhost/callback (any port)
```

Customer admin consent:

```bash
teams auth consent-url --tenant-id <customer-tenant-id-or-domain> --output json
```

This prints a Microsoft identity platform v2 admin-consent URL with an explicit
`scope` parameter for the CLI's default delegated Graph scopes.

For enterprises that require their own app registration, configure BYO mode:

```toml
[profiles.customer]
auth_app = "byo"
client_id = "11111111-1111-1111-1111-111111111111"
tenant_id = "22222222-2222-2222-2222-222222222222"
auth_flow = "device-code"
scopes = "User.Read Chat.ReadWrite ChatMessage.Send People.Read offline_access"
```

The optional `scopes` field replaces the default delegated scope string for
that profile, so a BYO app with admin-consented permissions (for example
`People.Read` for people search) can request them on every login without
passing `--scopes`. The value is used verbatim except that `offline_access` is
appended when missing. The default scope set is unchanged for profiles that
omit the field.

Then sign in:

```bash
teams --profile customer auth login --device-code
teams --profile customer auth doctor --output json
```

Official Microsoft trust checklist before broad external rollout:

- Complete Microsoft Entra publisher verification for the OSO app.
- Set clear Entra branding: display name, logo, publisher domain, homepage, privacy policy, and terms URLs.
- Document every delegated Graph scope requested.
- Use tenant-specific admin consent URLs for customer onboarding.
- Teams Store submission is not required for this CLI-only Graph app. It becomes relevant only if OSO ships a Teams app/bot package.

## Agent Authentication

For Teams message posting and most user-facing actions, use **delegated auth**.
Messages sent through Microsoft Graph appear as the signed-in user, and Microsoft
Graph does not generally support app-only tokens for normal live Teams
chat/channel message posting.

Delegated login defaults to the OSO multi-tenant public client app. Customers
can still bring their own Entra app by passing `--client-id` and `--tenant-id`
or configuring a profile; see
[`docs/auth-implementation-plan.md`](docs/auth-implementation-plan.md).

This CLI calls Microsoft Graph. Every token used by Graph commands must be a
Microsoft Graph access token. Tokens captured from the Microsoft Teams web or
desktop client, including `fossteams/teams-token` files such as
`~/.config/fossteams/token-teams.jwt`, are issued for Teams-specific audiences
and will fail against Graph with `InvalidAuthenticationToken: Invalid audience`.

```bash
# Browser-based login with OSO's public client app
teams auth login

# Device code flow with OSO's public client app
teams auth login --device-code

# Channel message reads require a broader Graph scope that often needs admin approval
teams auth login --device-code --scopes "User.Read ChannelMessage.Read.All offline_access"

# Browser-based login with a customer-owned app
teams auth login --client-id <client-id> --tenant-id <tenant-id>

# Browser login with an app whose registered redirect URI is http://localhost (no path)
teams auth login --client-id <client-id> --tenant-id <tenant-id> --redirect-uri http://localhost

# Device code flow with a customer-owned app
teams auth login --device-code --client-id <client-id> --tenant-id <tenant-id>
```

A delegated login saves `--client-id`, `--tenant-id` and `--redirect-uri` to the profile once it
succeeds, so the profile's next `teams auth login` reuses that app registration
instead of the built-in one. Environment variables and client credentials
logins are never saved; see [docs/auth.md](docs/auth.md).

Use **client credentials** only for commands backed by Graph application
permissions, such as supported read/admin automation. Do not use this as the
primary model for sending normal Teams messages:

```bash
# Environment variables for app-only Graph operations
export TEAMS_CLI_CLIENT_ID=<client-id>
export TEAMS_CLI_CLIENT_SECRET=<client-secret>
export TEAMS_CLI_TENANT_ID=<tenant-id>
teams auth login --client-credentials

# Pass a pre-obtained Microsoft Graph token directly
export TEAMS_CLI_ACCESS_TOKEN=<access-token>
teams team list  # no login step needed

# Explicit flags. A secret passed this way shows in process listings and
# shell history, so prefer TEAMS_CLI_CLIENT_SECRET outside a throwaway shell
teams auth login --client-credentials \
  --client-id <client-id> --client-secret <client-secret> --tenant-id <tenant-id>
```

Tokens are cached in the OS keyring — subsequent commands reuse the session without re-authentication.
An unattended process (a daemon, a server, a container) sets `TEAMS_CLI_TOKEN_STORE=file` to keep them
in `0600` files under the config directory instead, where no keychain dialog can block it.

Default delegated login asks for chat, channel-send, discovery, user lookup,
and presence scopes. It intentionally does not request
`ChannelMessage.Read.All`, because Microsoft marks that delegated scope as
admin-consent required. Use `--scopes` or a customer-owned app when a workflow
needs channel message reads. It does not request `Calendars.Read` either; the
`calendar` commands need it, so add it with `--scopes` (see [Calendar](#calendar)).

A session created before a scope was added to this default set keeps the
scopes it was granted. Run `teams auth login` again to consent to a newly
added one. A login that names its own scopes replaces the default set rather
than extending it, so `--scopes`, `TEAMS_CLI_SCOPES` and a profile's `scopes`
field do not pick up additions on their own — restate the whole list with the
new scope in it. `Presence.ReadWrite`, which the presence write commands need,
joined the defaults in this way.

**Credential resolution order**: CLI flags > environment variables > config file profiles.

Delegated scope resolution follows the same order: `--scopes` (or
`TEAMS_CLI_SCOPES`), then the profile's `scopes` field, then the built-in
default scope set.

The browser login's redirect URI follows it too: `--redirect-uri` (or
`TEAMS_CLI_REDIRECT_URI`), then the profile's `redirect_uri`, then
`http://localhost/callback`. The CLI listens on the URI's host and port for
the callback on the URI's path, and the URI must be registered on the app.
A URI without a port gets a free port from the OS at each login; the identity
platform ignores the port of a localhost redirect URI, so the registered URI
needs none.

When permissions are consented after login (for example an admin grants a new
delegated scope), `teams auth refresh` silently redeems the stored refresh
token for the resolved scopes — no browser or device code. Refresh tokens are
bound to the user and client, not to the originally requested scopes, so the
upgrade succeeds for any scope set already consented for the app. Without an
explicit override the stored token's scope is reused, so a plain refresh never
narrows a session. If consent is missing, the identity platform rejects the
request and the CLI prints the matching `consent-url` command to fix it.

### Why not import Teams client tokens?

Tools such as `fossteams/teams-token` are attractive because they avoid Entra
app registration and consent setup, especially in tenants where users cannot
approve third-party apps themselves. That is a real usability signal: `teams
auth login` should be easy to diagnose, should support browser and device-code
flows clearly, and should not make users reverse-engineer token audiences.

The supported fix is better Graph-native auth, not reusing Teams client tokens.
A Teams, Skype, ChatSvcAgg, or ID token cannot be converted into a Graph token
by this CLI. Use delegated login, device-code login, client credentials for
supported app-only Graph operations, or `TEAMS_CLI_ACCESS_TOKEN` only when the
token was explicitly acquired for Microsoft Graph.

## Agent Workflow Patterns

### Pattern 1: Read-Act-Respond

```bash
# Agent reads recent messages, decides how to respond
MESSAGES=$(teams message list --team $TEAM --channel $CHANNEL --output json)
# Parse with jq, pass to LLM, then act
echo "$MESSAGES" | jq -r '.data[].body.content' | my-agent-process
teams message send --team $TEAM --channel $CHANNEL --body "$RESPONSE"
```

### Pattern 2: Fan-Out Notifications

```bash
# Send a message to every channel in a team
teams channel list $TEAM_ID --output json | \
  jq -r '.data[].id' | \
  xargs -I{} teams message send --team $TEAM_ID --channel {} --body "Deploy v2.3.1 complete"
```

### Pattern 3: Real-Time Event Loop

```bash
# Listen for new messages via webhook and pipe to agent processing
teams listen --port 8080 | \
  jq --unbuffered 'select(.changeType == "created")' | \
  while IFS= read -r event; do
    my-agent-handler "$event"
  done
```

### Pattern 4: Stdin Composition

```bash
# Pipe any command output as a Teams message
kubectl get pods --namespace prod | \
  teams message send --team $TEAM --channel $CHANNEL --stdin

# Pipe a file as message body
cat report.md | teams message send --team $TEAM --channel $CHANNEL --stdin --content-type html
```

### Pattern 5: Conditional Error Handling

```bash
teams message send --team $TEAM --channel $CHANNEL --body "Hello"
case $? in
  0) echo "Sent" ;;
  3) teams auth login --device-code && retry ;;
  6) sleep 30 && retry ;;  # Rate limited
  5) echo "Channel not found" ;;
  *) echo "Unexpected error" ;;
esac
```

## Capabilities

### Authentication

```bash
teams auth login             # Interactive login (browser)
teams auth login --device-code  # Device code flow
teams auth login --client-credentials  # App-only Graph operations where supported
teams auth refresh           # Silently redeem the refresh token (picks up newly consented scopes)
teams auth status            # Check if session is valid (exit code 0/1)
teams auth consent-url       # Print admin consent URL for the active auth app
teams auth doctor            # Diagnose config and token state
teams auth list              # List profiles and the account each one holds
teams auth switch <profile>  # Switch active profile
teams auth logout            # Clear stored credentials
teams auth token             # Export access token to stdout
```

### Teams

```bash
teams team list              # List joined teams
teams team get <team-id>     # Get team details
teams team create --name "Engineering" [--description "..."]
teams team update <team-id> --name "New Name"
teams team delete <team-id>
teams team clone <team-id> --name "Cloned Team" [--parts apps,tabs,settings,channels,members]
teams team archive <team-id>
teams team unarchive <team-id>
teams team members list <team-id>
teams team members add <team-id> --user-id <user-id> [--role owner]
teams team members remove <team-id> <member-id>
```

### Channels

```bash
teams channel list <team-id>
teams channel get <team-id> <channel-id>
teams channel create <team-id> --name "releases" [--description "..."] [--type private]
teams channel update <team-id> <channel-id> [--name "..."] [--description "..."]
teams channel delete <team-id> <channel-id>
teams channel members list <team-id> <channel-id>
teams channel members add <team-id> <channel-id> --user-id <user-id>
teams channel members remove <team-id> <channel-id> <member-id>
```

### Messages

```bash
teams message send --team <team-id> --channel <channel-id> --body "Hello"
teams message send --chat <chat-id> --body "Hello"
teams message send --team <team-id> --channel <channel-id> --body "<h1>Rich</h1>" --content-type html
teams message send --chat <chat-id> --mention <user-id-or-upn> --body "Please review and send the drafts."
teams message send --chat <chat-id> --mention <user-id-or-upn> --body "Hey {@0}, could you review this?"
teams message send --chat <chat-id> --quote <msg-id> --body "Yes, that works."
teams message send --team <team-id> --channel <channel-id> --mention <user-id> --mention <user-id> --body "Deploy is going out now."
teams message send --team <team-id> --channel <channel-id> --subject "Release plan" --body "Details inside."
echo "Build passed" | teams message send --team <team-id> --channel <channel-id> --stdin
teams message list --team <team-id> --channel <channel-id>
teams message list --team <team-id> --channel <channel-id> --message-id <root-message-id> --all-pages
teams message list --chat <chat-id>
teams message get --team <team-id> --channel <channel-id> --message <msg-id>
teams message get --team <team-id> --channel <channel-id> --reply <reply-id> <parent-msg-id>
teams message get --chat <chat-id> <msg-id>
teams message attachments delete --chat <chat-id> --message <msg-id> [--index N] --yes
teams message reply --team <team-id> --channel <channel-id> --message <msg-id> --mention <user-id-or-upn> --body "Thanks!"
teams message update --team <team-id> --channel <channel-id> --message <msg-id> --body "Corrected"
teams message update --team <team-id> --channel <channel-id> --message <msg-id> --subject "New subject" --body "Corrected"
teams message update --chat <chat-id> --message <msg-id> --body "Corrected"
teams message update --chat <chat-id> --message <msg-id> --mention <user-id-or-upn> --body "Corrected, {@0}"
teams message update --team <team-id> --channel <channel-id> --reply <reply-id> <parent-msg-id> --content-type html --body "<p>Corrected</p>"
teams message delete --chat <chat-id> --message <msg-id> --yes
teams message delete --team <team-id> --channel <channel-id> --message <msg-id> --yes
teams message undelete --chat <chat-id> --message <msg-id>
teams message react --team <team-id> --channel <channel-id> --message <msg-id> --reaction like
teams message unreact --team <team-id> --channel <channel-id> --message <msg-id> --reaction like
teams message react --chat <chat-id> --message <msg-id> --reaction eyes
teams message react --team <team-id> --channel <channel-id> --reply <reply-id> --message <parent-msg-id> --reaction like
teams message unreact --chat <chat-id> --message <msg-id> --reaction 👀
teams message pin --chat <chat-id> --message <msg-id>
teams message unpin --chat <chat-id> --message <msg-id>
```

`message list --message-id ROOT_MESSAGE_ID` lists the replies under that channel thread root. To act on one reply, `message get`, `update`, `react`, `unreact`, `delete` and `undelete` take `--reply REPLY_ID` with `--team` and `--channel`; the message ID is then the parent post. The global `--page-size` and `--all-pages` options apply to the replies collection.

`message pin` and `unpin` work in chats only: Microsoft Graph has no pinned messages for channel posts, so `--team`/`--channel` is refused with exit code 2. In a chat the pinned-message ID is the message ID, so `unpin` takes the same ID as `pin` (`--pinned-message-id` still works as an alias). Pinning a pinned message again succeeds without effect; unpinning a message that is not pinned exits with code 5.

`message send --chat CHAT_ID --attach FILE` uploads to your OneDrive and attempts
to share the file with the chat's other members without notification email.
Discovery needs `User.Read` and a chat-member read scope such as `Chat.ReadBasic`;
upload and sharing need `Files.ReadWrite`. Object IDs are used only for a tenant
confirmed to match the sender's; other recipients use email. Lookup or sharing
failures warn on stderr and allow upload/send to continue. Members without a
usable address are reported for manual sharing from OneDrive.

`message attachments delete ... --yes` removes those uploads from your OneDrive
(`--index N` for one item, numbered as in `attachments list`). Only files in
your own OneDrive are deleted; inline images, files shared by others and
channel files are skipped with a reason. The message and its file card stay;
use `message delete` for the message.

The `--mention USER` flag on `message send`, `message reply` and `message update` tags a person as a real Teams @mention — the kind that pings
them, not literal `@Name` text. The flag is repeatable and `USER` may be an Entra object ID
or UPN; the display name is resolved through Microsoft Graph. It works for chat sends,
channel sends, and channel replies. Graph requires an HTML body plus a synchronized
`mentions` array, so the CLI builds both: a plain-text body is safely converted to HTML (escaped, line breaks
preserved), the `<at>` elements are prepended in flag order, and a mention by itself counts
as a body (`--body` optional on send and reply). Raw `<at>` markup typed into an HTML body is rejected with
exit code 2 before anything is sent.

To place a mention inside the sentence, write `{@N}` in the body, `N` being the 0-based
position of the `--mention` flag: `--mention sophie@contoso.com --body "Hey {@0}, could you
review this?"`. `{@}` means `{@0}` when there is one `--mention`. It works for text and HTML
bodies; a person placed twice gets two `<at>` elements. With tokens, every `--mention` must be
placed and every token must match a `--mention`, or the command exits with code 2. Write
`{{@0}}` for the literal text `{@0}`, with or without `--mention`. A body with no `{@N}` or
`{@}` tokens is sent as before.

`message update --mention USER` sends the body and the `mentions` array together, so an edit
can add a mention or keep an existing one. The edit replaces the body: repeat `--mention`
for each mention that should stay.

`message send --subject TEXT` sets the subject line on a channel root message — the bold
title Teams shows above the body, the same field the Teams client offers behind "Add a
subject". Channel messages only: chat messages have no subject, so `--subject` with
`--chat` is rejected as invalid input. `message list` and `message get` return the
subject Graph stores, so a posted subject survives a read-back. Human message lists
include a Subject column; plain lists include subjects even when the first message
is untitled. JSON continues to omit the subject field when it is absent.

`message update` keeps a channel root post's subject and any message's importance.
Graph resets both when an edit leaves them out (a subject to none, `high` to `normal`,
and it refuses to edit an `urgent` message), so the CLI reads the message first and
sends them back. `message update --subject TEXT` replaces the subject and `--subject ""`
removes it. Chat messages and replies have no subject, so `--subject` with `--chat` or
`--reply` exits 2. Reading a channel message needs `ChannelMessage.Read.All`; without
it, an edit of a root post stops with exit code 4 unless `--subject` is given, and other
edits go ahead without keeping the importance.

`message send --chat CHAT_ID --quote MESSAGE_ID` sends a quote-reply, as the
Teams client's Reply does in a chat: the quoted message renders as a card above
the new text. It goes through Graph's `replyWithQuote` action, which builds the
quote card and its preview itself. Repeat `--quote` to quote several messages
of the same chat in one reply (Graph accepts up to 5). Mentions, inline images
and attachments combine with it as on any other send. Chats only; channel
messages use `message reply` threads instead.

```bash
teams message send --chat <chat-id> \
  --mention sophie@example.com \
  --body "Please review and send the drafts." --output json

teams message send --team <team-id> --channel <channel-id> \
  --mention <user-id-1> --mention <user-id-2> \
  --body "Deploy is going out now."

teams message reply --team <team-id> --channel <channel-id> \
  --message-id <root-message-id> --mention sophie@example.com \
  --body "I have picked this up."

teams message send --chat <chat-id> \
  --mention sophie@example.com --mention <user-id> \
  --body "Hey {@0}, could you review this? cc {@1}"

teams message update --chat <chat-id> <msg-id> \
  --mention sophie@example.com --body "Hey {@0}, could you review this today?"
```

Reactions accept either a channel (`--team` with `--channel`) or a chat (`--chat`), never both.
Microsoft Graph expects the reaction as an emoji character, so a reaction may be given as the
character itself (any emoji works) or as a name that the CLI translates for you: the classic
Teams reactions `like` 👍, `heart` ❤️, `laugh` 😆, `surprised` 😮, `sad` 🙁, `angry` 😠, plus
`thumbsup`, `thumbsdown`, `eyes`, `tada`, `rocket`, and `fire`. A user has one reaction per
message, so reacting again replaces the previous one; unreacting a reaction that is not set is
a no-op. `message list` and `message get` include each message's `reactions` in their output.

### Chats

```bash
teams chat list
teams chat list --order-by activity        # newest message first, with lastMessagePreview on each chat
teams chat get <chat-id>
teams chat create --type oneOnOne --members <user-id-1>,<user-id-2>
teams chat create --type oneOnOne --members <your-user-id>,<guest-user-id>:guest   # chat with a guest user
teams chat hide <chat-id>
teams chat unhide <chat-id>
teams chat members list <chat-id>
teams chat members add <chat-id> --user-id <user-id>                  # new member sees no earlier messages
teams chat members add <chat-id> --user-id <user-id> --history all    # new member sees the whole chat history
teams chat members add <chat-id> --user-id <user-id> --history 2026-11-01T00:00:00Z   # history from that time on
teams chat members remove <chat-id> <member-id>
```

### Presence

```bash
teams presence get                      # Your own presence
teams presence get --user-id <user-id>  # Another user's presence
teams presence get-batch --user-ids <id1>,<id2>
teams presence set --availability Available --activity Available
teams presence set --availability Busy --activity InACall --expiration PT1H
teams presence clear
teams presence set-preferred --availability Offline     # "Appear offline"
teams presence set-preferred --availability Busy --expiration PT8H
teams presence clear-preferred
teams presence status --message "In deep focus" [--expiry <datetime>]
```

An account used only through the CLI, such as a bot's, shows Offline in Teams,
because no Teams client holds a presence session for it. To show it as
Available while it works, turn on `--hold-presence`, `TEAMS_CLI_HOLD_PRESENCE=true`,
or `hold_presence = true` in its profile (flag, then variable, then profile;
`--hold-presence=false` turns it off for one command). It is off by default:
Graph ranks an Available session above an idle client's Away, so holding
presence on a person's own account would keep them shown as Available while a
script or agent polls in their absence.

When it is on, every Graph command except `auth`, `config`, `completions`,
`listen` and `presence` first sets the CLI's own presence session to
`Available`/`Available`, expiring after one hour, in parallel with the command.
It refreshes the session at most once every four minutes per profile. Graph
fades an Available session that is not refreshed to AvailableInactive after five
minutes and to Away five minutes later, so the account shows green while
commands keep coming, Away within ten minutes of the last one, and Offline an
hour after the last refresh. The write is best-effort: it makes one attempt with
a timeout of at most ten seconds, a failure prints a warning, and the command
still succeeds or fails on its own. A command that fails as a usage error (exit
code 2) does not wait for the write; one already sent is not recalled. A session
from `presence set` is left alone until it expires, and a preferred presence
such as "Appear offline" still outranks it. Turning it off does not end a
session an earlier command opened; `presence clear` does. A token whose claims
mark it app-only skips it. It needs the `Presence.ReadWrite` scope, which is in
the default login scopes.

Graph keys a presence session to the application that opened it. `set` and
`clear` send that application's ID as the session ID — a configured
`client_id`, or the one the access token was issued to — and report it back, so
a `clear` run under different configuration than the `set` is visible. `clear`
succeeds either way and reports what Graph answered: `presence_cleared` when it
closed a session, `no_presence_session` when it knew of none under that ID —
which is also what a retry sees when the attempt before it succeeded but its
response was lost.

Graph accepts five `--availability`/`--activity` pairs: `Available`/`Available`,
`Busy`/`InACall`, `Busy`/`InAConferenceCall`, `Away`/`Away` and
`DoNotDisturb`/`Presenting`. `--expiration` takes an ISO 8601 duration between
`PT5M` and `PT4H` and is checked before the request is sent; leaving it out
applies Graph's own five-minute default, so a presence set this way lapses on
its own either way.

A preferred presence is a second layer above the sessions. Graph ranks it over
every session's state for as long as at least one session exists, which is how
the Teams client's "Appear offline" works: it is the preferred pair
`Offline`/`OffWork`, and it hides whatever `set` or a signed-in client reports
underneath. `set-preferred` takes one of the six availabilities Graph accepts,
`Available`, `Busy`, `DoNotDisturb`, `BeRightBack`, `Away` or `Offline`, and
sends the one activity Graph pairs with it, reporting both back. Its
`--expiration` is a positive ISO 8601 duration written in whole day, hour,
minute and second units, `P1D` included; left out,
Graph applies one day for `Busy` and `DoNotDisturb` and seven days for the
rest. `clear-preferred` removes the override so the sessions show through
again. With no session at all the user reads `Offline` whatever the preferred
presence says, so an account that is never signed into a Teams client needs
`set` as well as `set-preferred` to appear available.

### Search

```bash
teams search messages --query "quarterly review"
teams search users --query "John"
teams search teams --query "engineering"
```

### Tags

```bash
teams tag list <team-id>
teams tag get <team-id> <tag-id>
teams tag create <team-id> --name "Frontend" --members <user-id-1>,<user-id-2>
teams tag delete <team-id> <tag-id>
teams tag add-member <team-id> <tag-id> --user <user-id>
teams tag remove-member <team-id> <tag-id> --user <user-id>
```

### Meetings

```bash
teams meeting list
teams meeting get <meeting-id>
teams meeting create --subject "Standup" --start "2026-03-15T10:00:00Z" --end "2026-03-15T10:30:00Z"
teams meeting delete <meeting-id>
teams meeting join-url <meeting-id>
teams meeting attendance <meeting-id>
```

### Calendar

Read-only: what is in your calendar and when you are free. `meeting list` shows only online
meetings you created; `calendar` reads every event in your default calendar, with each
occurrence of a recurring meeting.

```bash
teams calendar list
teams calendar list --from 2026-03-16 --to 2026-03-21 --tz Europe/London
teams calendar list --from 2026-03-16T09:00:00Z --to 2026-03-16T17:30:00Z \
  --response accepted --response organizer --show-as busy --show-as oof
teams calendar get <event-id> --tz Europe/London
teams calendar free --from 2026-03-16T09:00 --to 2026-03-16T17:30 --tz Europe/London --duration 30
teams calendar busy --from 2026-03-16T09:00 --to 2026-03-16T17:30 --tz Europe/London
```

These commands need the delegated permission `Calendars.Read`, which is not in the default
login scopes. Sign in with it once (keep the scopes your other commands use):

```bash
teams auth login --scopes "User.Read Team.ReadBasic.All Channel.ReadBasic.All ChannelMessage.Send Chat.ReadWrite ChatMessage.Send ChatMessage.Read User.ReadBasic.All Presence.Read.All Presence.ReadWrite offline_access Calendars.Read"
```

If Graph refuses the read (403), the command exits 4 (`PERMISSION_DENIED`). When the token lacks
the permission, a hint names it and says how to get it.

- `--from` and `--to` are ISO 8601. With an offset or `Z` they are exact. Without one
  (`2026-03-16T09:00`, `2026-03-16`) they are read in the `--tz` zone; a bare date is the start
  of that day. Without `--from` the range starts now; without `--to` it ends at the end of the
  day `--from` is in.
- `--tz` takes an IANA name such as `Europe/London`. It defaults to the system time zone, or to UTC
  with a warning if that has no name. In `list` and `get`, `start` and `end` are wall-clock times
  in that zone (`{"dateTime": "2026-03-16T09:00:00.0000000", "timeZone": "Europe/London"}`).
  `free` and `busy` print RFC 3339 times with that zone's offset, and tables show the offset too.
  The rules come from the system's time zone data, or a bundled copy for a zone it lacks, so keep
  the system up to date.
- `list` prints every event in the range, whatever `--page-size` is, in order of when they start in
  the `--tz` zone. It leaves cancelled events out unless `--include-cancelled` is given.
  `--response` (`accepted`, `tentative`, `organizer`, `declined`, `none`) and `--show-as` (`busy`,
  `tentative`, `free`, `oof`, `workingElsewhere`) can be repeated.
- `free` lists the gaps of at least `--duration` minutes; `busy` lists the merged busy intervals
  with the events behind each. An event blocks when you organize it or have accepted or
  tentatively accepted it, and it is not cancelled and not shown as free or working elsewhere.
  Events you declined or have not answered do not block. `--ignore-tentative` lets events you tentatively accepted, or
  that show as tentative, not block. Both read every event in the range whatever `--page-size`
  is, and neither applies working hours: pass the hours you mean as `--from` and `--to`.
- JSON events keep `id`, `subject`, `start`, `end`, `isAllDay`, `showAs`,
  `responseStatus.response`, `isCancelled`, `isOnlineMeeting`, `onlineMeeting.joinUrl`,
  `organizer` and `location`; `get` adds `attendees` (with each `status.response`) and
  `bodyPreview`. An all-day event's `end` is the midnight after its last day, as Graph gives it;
  the table shows the last day.
- `list` and `get` JSON times have no offset, so in the hour that repeats when the clocks go back
  they do not say which pass is meant. Use `--tz UTC` there, or `busy`, which prints offsets.

### Notifications

```bash
teams notify send --user <user-id> --topic "New Assignment" \
  --activity-type taskCreated --preview "You have a new task"
teams notify send-to-team <team-id> --topic "Deploy" \
  --activity-type deploymentComplete --preview "v2.3.1 deployed"
teams notify send-to-chat <chat-id> --topic "Update" \
  --activity-type statusUpdate --preview "Status changed"
```

### Apps & Tabs

```bash
teams app list <team-id>
teams app install <team-id> --app-id <catalog-app-id>
teams app uninstall <team-id> --app-id <installation-id>
teams tab list <team-id> <channel-id>
teams tab create <team-id> <channel-id> --app-id <app-id> --name "Wiki" --content-url <url>
teams tab delete <team-id> <channel-id> --tab-id <tab-id>
```

### Files

```bash
teams file list --team <team-id> --channel <channel-id>
teams file get --team <team-id> --channel <channel-id> --file-id <id>
teams file upload --team <team-id> --channel <channel-id> --file ./report.pdf
teams file download --team <team-id> --channel <channel-id> --file-id <id> --path ./local.pdf
teams file delete --team <team-id> --channel <channel-id> --file-id <id>
teams file share --team <team-id> --channel <channel-id> --file-id <id> --scope organization
```

### Subscriptions & Webhooks

```bash
# Create a subscription for real-time change notifications
teams subscribe create \
  --resource "/teams/{team-id}/channels/{channel-id}/messages" \
  --change-type created,updated \
  --webhook-url https://your-endpoint/webhook
# Over one hour, Graph also needs --lifecycle-url https://your-endpoint/lifecycle
teams subscribe list
teams subscribe renew <subscription-id> [--expiration <datetime>]
teams subscribe delete <subscription-id>

# Start a webhook listener (outputs NDJSON to stdout)
teams listen --port 8080
teams listen --port 8080 | jq '.changeType, .resource'
```

The listener binds `127.0.0.1` unless `--bind` says otherwise (`--bind 0.0.0.0` for all interfaces). It answers Graph's validation request and accepts notifications on `/`, `/webhook` and `/lifecycle`, so one tunnel can serve both `--webhook-url` and `--lifecycle-url` (Graph validates both when the subscription is created). Each line is one notification with every field Graph sent except `clientState`, plus `"kind": "change"` or, for lifecycle events (`lifecycleEvent`), `"kind": "lifecycle"`.

Pass the subscription's `--client-state` to `listen` too (or set `TEAMS_CLI_CLIENT_STATE`) and notifications without that `clientState` are dropped with a warning on stderr. Without it, anyone who can reach the port can inject lines, and the listener says so at startup.

**Note:** Microsoft Graph requires HTTPS for webhook URLs. Use [ngrok](https://ngrok.com) or similar:

```bash
export TEAMS_CLI_CLIENT_STATE="$(openssl rand -hex 16)"
ngrok http 8080
teams subscribe create --resource "/teams/all/messages" \
  --change-type created --webhook-url https://xxxx.ngrok.io/webhook \
  --client-state "$TEAMS_CLI_CLIENT_STATE"
teams listen --port 8080
```

#### Running behind a relay

A relay can forward notifications to `teams listen` instead of Graph calling it directly:

- POST the raw Graph body, `{"value":[...]}`, to `/`, `/webhook` or `/lifecycle`.
- Graph's validation request (`?validationToken=`) needs a synchronous reply within 10 seconds, so answer it at the public edge (echo the decoded token as `text/plain`) rather than forwarding it.
- Bind to the interface the relay uses with `--bind`, and set `--client-state` so forged posts are dropped.

Responses:

| Status | Meaning | Relay should |
|--------|---------|--------------|
| 202 | Queued for stdout, or dropped for a wrong `clientState` | Not retry |
| 400 | Body is not a notification collection | Not retry |
| 408 | Body not received within 10 seconds | Retry |
| 413 | Body over 1 MiB | Not retry |
| 503 | Output queue full (stdout reader is behind), or shutting down | Retry with backoff |

At most 64 connections are served at once; others wait. Headers must arrive within 10 seconds.

On Ctrl+C or SIGTERM the listener stops accepting, answers 503, and writes out every notification it already answered 202, however long stdout takes. A second signal abandons the rest. If any acknowledged notification is not written (second signal, or stdout closed), it prints how many on stderr and exits 1.

### User Lookup

```bash
teams user me
teams user get <user-id-or-upn>
teams user list
teams user resolve <name-or-email>            # scope-aware candidate search
teams user resolve "jane smith" --max-chats 500
```

`user resolve` turns a colleague reference into user-ID candidates, trying
each lookup path the token's scopes allow and skipping past the ones that
403: exact `/users/{q}` lookup (baseline scopes), People API search
(`People.Read`, verified back to `/users/{userPrincipalName}` before an object
ID is returned), and finally a sweep of shared group/meeting chat rosters
(baseline scopes, bounded by `--max-chats`). An email query matches only the full address and
ends the sweep early; bare name or alias queries keep scanning to the bound
so namesakes in other chats aren't silently missed. Ambiguous names return
every match — candidates carry `jobTitle`/`department` where available to
tell namesakes apart, plus a `via` field (`upn` | `people-search` | `roster`)
so callers can judge match confidence, and a `stages` report shows what was
attempted, including a `skippedChats` count when unreadable rosters made the
sweep incomplete. A degraded Graph (rate limiting, 5xx) aborts with that
error rather than reporting a false miss. No candidates means exit code 5.

### Configuration

```bash
teams config path            # Show config file path
teams config show            # Show current config
teams config set <key> <value>
teams config get <key>
teams config init            # Create default config file
```

## Resilience & Rate Limiting

The Graph API client handles transient failures automatically:

- **Retry with exponential backoff** on 429 (rate limited), 5xx and network errors
- **Respects `Retry-After` header** from Microsoft Graph, seconds or HTTP date, capped at 300s
- **No duplicate writes**: a POST is retried only on 429 or when no connection was made. After a 5xx or a network failure once sent it fails (exit 8 or 7) with a hint to check before re-sending. Read-only POSTs (search, presence batch) retry like a GET
- **Configurable**: `--retry <max>` flag, or `network.max_retries` in config
- **Pagination**: `--all-pages` fetches all results; `--page-size` controls batch size

Agents should treat exit code 6 (rate limited) as "retry later" — the CLI has already retried internally.

## Multi-Profile Support

Manage multiple tenants, delegated users, or service principals:

```bash
teams --profile prod auth login --device-code
teams --profile staging auth login --device-code --client-id ... --tenant-id ...

teams --profile prod team list
teams --profile staging message send --team <id> --channel <id> --body "Deployed"
```

Config file (`~/.config/teams-cli/config.toml` on Linux, `~/Library/Application Support/teams-cli/config.toml` on macOS, `%APPDATA%\teams-cli\config.toml` on Windows):

```toml
[default]
profile = "prod"

[output]
format = "auto"    # auto, json, human, plain
color = true
page_size = 50

[network]
timeout = 30
max_retries = 3
retry_backoff_base = 2

[profiles.prod]
tenant_id = "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
auth_flow = "device-code"

[profiles.staging]
auth_app = "byo"
client_id = "yyyyyyyy-yyyy-yyyy-yyyy-yyyyyyyyyyyy"
tenant_id = "yyyyyyyy-yyyy-yyyy-yyyy-yyyyyyyyyyyy"
auth_flow = "device-code"

[profiles.bot]
hold_presence = true   # show this CLI-only account as Available while it runs commands
```

## Environment Variables

| Variable | Description |
|----------|-------------|
| `TEAMS_CLI_CLIENT_ID` | Azure AD application (client) ID |
| `TEAMS_CLI_CLIENT_SECRET` | Azure AD client secret |
| `TEAMS_CLI_TENANT_ID` | Azure AD tenant ID |
| `TEAMS_CLI_REDIRECT_URI` | Redirect URI for the browser login (same precedence as `--redirect-uri`; not saved to the profile) |
| `TEAMS_CLI_PROFILE` | Named credential profile (overridden by `--profile`; an explicit value beats the config's `default.profile`) |
| `TEAMS_CLI_SCOPES` | Delegated OAuth scopes for login (same precedence as `--scopes`; ignored by client credentials) |
| `TEAMS_CLI_ACCESS_TOKEN` | Pre-obtained Microsoft Graph access token (skips login entirely; `--profile`/`TEAMS_CLI_PROFILE` do not affect which token is used) |
| `TEAMS_CLI_HOLD_PRESENCE` | `true`/`1`/`yes`/`on` does what `--hold-presence` does: Graph commands keep the account's presence Available; `false`/`0`/`no`/`off` overrides a profile's `hold_presence = true` |
| `TEAMS_CLI_CLIENT_STATE` | Secret `teams listen` requires in each notification's `clientState` (same as `--client-state`) |
| `HTTPS_PROXY` | Proxy for all HTTPS requests (`NO_PROXY` lists hosts to reach directly) |
| `SSL_CERT_FILE` / `SSL_CERT_DIR` | PEM certificate bundle / directories of PEM files to trust on top of the operating system's certificate store (on Linux in place of the system bundle, as with OpenSSL); see [troubleshooting](docs/troubleshooting.md#network_error-behind-a-tls-inspecting-proxy) |
| `RUST_LOG` | Tracing filter (e.g., `debug`, `teams=trace`) |

## Verbosity

```bash
teams team list              # Warnings only (stderr)
teams -v team list           # Info level
teams -vv team list          # Debug level
teams -vvv team list         # Trace level
```

Trace output goes to stderr, never polluting stdout JSON.

## Shell Completions

```bash
teams completions bash >> ~/.bashrc
teams completions zsh >> ~/.zshrc
teams completions fish > ~/.config/fish/completions/teams.fish
teams completions powershell > teams.ps1
```

## Man Pages

Man pages are maintained under `docs/man/` and included in release archives:

```bash
man ./docs/man/teams.1
man ./docs/man/teams-config.5
man ./docs/man/teams-auth.7
man ./docs/man/teams-agent-contract.7
man ./docs/man/teams-examples.7
```

## Development

```bash
cargo build                          # Debug build
cargo build --release                # Release build
cargo test --all-targets             # All tests (unit + integration)
cargo test --lib --bins              # Unit tests only
cargo fmt -- --check                 # Check formatting
cargo clippy --all-targets -- -D warnings  # Lint
```

By default a debug build keeps its tokens and config under `teams-cli-dev`, apart from an
installed release; see "Storage namespace" in [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing

We welcome issues and PRs. Please see [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

## Security

See [SECURITY.md](SECURITY.md) for our security policy and how to report vulnerabilities.

## License

MIT — see [LICENSE](LICENSE).
