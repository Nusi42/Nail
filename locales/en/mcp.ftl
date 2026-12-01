# Nail — English UI strings: MCP clients, grants and audit log (M1b WP23).
#
# Owned by that work package; message ids start with the prefixes listed in
# ui/src/features/mcp/messages.ts.

## Settings → MCP clients

# Layout label of the settings tab (`label="@mcp.settings.tab"`).
mcp-settings-tab = { mcp-clients-label }
mcp-clients-label = MCP clients
mcp-clients-intro = AI agents and tools connect to Nail over MCP. Each client gets its own token and sees nothing until you grant it access. Every call is logged below.
mcp-clients-empty = No MCP clients yet.
mcp-server-running = The MCP server listens on { $url }
mcp-server-stopped = The MCP server is not running.

mcp-client-name = Client name
mcp-client-create = Create client
mcp-client-name-taken = A client with this name already exists.
mcp-client-state-granted = Has access
mcp-client-state-no-access = No access yet
mcp-client-state-revoked = { common-revoked }
mcp-client-token-hint = Token …{ $hint }
mcp-client-last-used = Last used { $time }
mcp-client-never-used = Never used
mcp-client-revoke = Revoke…
mcp-client-revoke-question = Revoke “{ $name }”?
mcp-client-revoke-detail = Its token stops working at once; its log entries stay.
window-revoke-mcp-client = { mcp-client-revoke-yes }
mcp-client-revoke-yes = Revoke client

## The token, shown once

mcp-token-title = Token for “{ $name }”
mcp-token-once = Copy this token now. Nail keeps only a fingerprint of it and cannot show it again.
mcp-token-copy = Copy token
mcp-token-copied = { common-copied }
mcp-token-copy-failed = Copying failed. Select the token and copy it by hand.
mcp-token-usage = HTTP clients send it as “Authorization: Bearer <token>”. Clients that start a program use: nail mcp --client { $name } (with the token in the NAIL_MCP_TOKEN environment variable).
mcp-token-next = The client has no access yet: choose what it may read below.

## Grants

mcp-grant-label = Access of { $name }
mcp-grant-empty = This client has no access. Choose at least one permission and one account.
mcp-grant-scopes = { common-permissions }
mcp-scope-read = Read mail
mcp-scope-read-hint = Accounts, folders, messages, threads, search and rules.
mcp-scope-raw-source = Original message source
mcp-scope-raw-source-hint = The complete message as received, with all headers.
mcp-scope-attachments = { common-attachments }
mcp-scope-attachments-hint = The content of attached files.
mcp-scope-encrypted = Encrypted messages
mcp-scope-encrypted-hint = Content of encrypted messages.
mcp-scope-context = What is on screen
mcp-scope-context-hint = The open message, selected text and the draft you are writing. Nail shows an indicator whenever the client reads it.
mcp-grant-accounts = { common-accounts }
mcp-grant-all-accounts = All accounts, including ones added later
mcp-grant-chosen-accounts = Accounts it may use
mcp-grant-folders = Hidden folders
mcp-grant-hidden-folders = Folders it cannot see
mcp-grant-hidden-folders-hint = Mail in these folders stays hidden from the client, also in searches.
mcp-grant-saved = { common-access-saved }

## Audit log

mcp-audit-label = MCP activity
mcp-audit-show-all = Show activity of all clients
mcp-audit-more = Show older entries
mcp-audit-empty = No activity yet.
mcp-audit-client = Client
mcp-audit-call = Call
mcp-audit-detail = Detail
mcp-audit-unknown-client = Unknown client
mcp-audit-kind-resource = Read
mcp-audit-kind-subscribe = Watch
mcp-audit-kind-tool = Tool
mcp-audit-kind-prompt = Prompt
mcp-audit-kind-connect = Connect
mcp-audit-outcome-allowed = Allowed
mcp-audit-outcome-denied = { common-denied }
mcp-audit-outcome-declined = { common-declined }
mcp-audit-outcome-error = { common-failed }

## On-screen indicator

mcp-indicator-label = Agent activity
mcp-indicator-reading = { $client } is reading what is on your screen
mcp-indicator-editing = { $client } is editing your draft
mcp-indicator-dismiss = Hide agent indicator

## MCP settings (M2c, nail_api::mcp::McpSettingsIssue)

mcp-settings-issue-port = Choose a port between 1024 and 65535.

## Rate limits (M4a, ADR 0079; McpRateLimitIssue)

mcp-rate-limit-issue-zero = A limit cannot be 0. Remove the client's permissions instead.
mcp-rate-limit-issue-too-high = A limit can be at most 10,000.

## Writing scopes, rate limits, confirmations (M4a WP104, ADR 0079)

mcp-grant-write-scopes = What it may change
mcp-grant-write-intro = Changes go through Nail like your own. You can undo them { undo-window } in the activity log below, and mail changes also from the notice in the mail window; sent mail, answers to invitations and permanent deletes cannot be undone. What the client has to ask you about first is set under “Confirmations” below; deleting always asks.
mcp-scope-organize = Organize mail
mcp-scope-organize-hint = Flag, tag, mark as read, move, archive and snooze messages, and move them to Trash (Trash always asks first).
mcp-scope-permanent-delete = { action-kind-permanent-delete }
mcp-scope-permanent-delete-hint = Delete messages for good. Always asks first, every time.
mcp-scope-draft = { action-kind-draft }
mcp-scope-draft-hint = Create and change drafts, and edit the draft you have open.
mcp-scope-send = { action-kind-send }
mcp-scope-send-hint = Send drafts, invitations and answers to invitations.
mcp-scope-calendar = Change calendars
mcp-scope-calendar-hint = Create and change events and answer invitations.
mcp-scope-pim = Change contacts and tasks
mcp-scope-pim-hint = Create and change contacts and tasks.
mcp-scope-rules = { common-filter-rules }
mcp-scope-rules-hint = Create filter rules and test them.
mcp-rate-label = Limits for { $name }
mcp-rate-title = Limits
mcp-rate-intro = Calls over a limit are refused and shown as denied in the activity.
mcp-rate-requests = Calls per minute
mcp-rate-requests-hint = Reading, searching, tools and prompts together.
mcp-rate-requests-unlimited = No limit for calls
mcp-rate-writes = Changes per minute
mcp-rate-writes-hint = Every call of a writing tool, whether it runs, asks or is refused.
mcp-rate-writes-unlimited = No limit for changes
mcp-rate-sends = Messages sent per hour
mcp-rate-sends-hint = Sent mail, invitations and answers to invitations.
mcp-rate-sends-unlimited = No limit for sending

mcp-rate-saved = Limits saved.
mcp-rate-defaults = Use the default limits
mcp-client-pending =
    { $count ->
        [one] { $name } is waiting for your confirmation.
       *[other] { $name } is waiting for { $count } confirmations.
    }

## R9 (ADR 0259): the Undo column of the activity log

# $call (string) — the tool or operation, e.g. "update_messages"; $time — when it ran
mcp-audit-undo-label = Undo “{ $call }” of { $time }
# $plugin (string) — the plug-in's name
mcp-audit-plugin-label = Changes of “{ $plugin }”
mcp-audit-plugin-empty = The plug-in has not changed anything yet.
