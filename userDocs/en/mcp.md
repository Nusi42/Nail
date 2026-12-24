# Connecting AI agents (MCP)

Nail can give AI agents and tools access to your mail, calendars, contacts
and tasks through the [Model Context Protocol](https://modelcontextprotocol.io)
(MCP). You decide which agent may read what and what it may change, every
call is logged. Deleting always asks you first, and sending asks unless
you allowed it.

## How access works

- Each agent is an **MCP client** with its own **token** (a long random
  password). You create clients in **Settings → Agents (MCP)**.
- A new client can read **nothing** until you grant it access.
- You choose **permissions** and **accounts** per client, and you can hide
  single folders.
- Agents can only **change** something with a writing permission, and
  every change goes through the same operation queue as your own. Deleting
  always asks you in Nail; sending, invitations and filter rules ask
  unless you allow them for that client ([confirmations](#confirmations)).
- Every call an agent makes appears in the **activity log**, including
  refused ones. Its changes you can undo there for an hour
  ([what agents can change](#what-agents-can-change)).
- Each client has **limits**: how many calls, changes and sent messages
  it may make ([limits](#limits)).
- You can **revoke** a client at any time. Its token stops working
  immediately; its log entries stay.

Nail's MCP server only listens on your own computer (`127.0.0.1`). Other
computers on the network cannot reach it.

## Adding a client

1. Open **Settings → Agents (MCP)**.
2. Type a name for the agent, for example `Claude Desktop`, and choose
   **Create client**.
3. Nail shows the client's **token once**. Copy it now: Nail only keeps a
   fingerprint of the token and cannot show it again. If you lose it,
   revoke the client and create a new one.
4. Choose what the client may read and change (see below) and press
   **Save** in the bar at the bottom of the section. Nothing is granted
   before that. **Revoke…** asks before it stops the client's token.
5. Configure the agent with the token (see "Configuring your agent").

## Permissions

| Permission | What the agent can read |
| --- | --- |
| Read mail | Accounts, folders, messages (headers, text and HTML), threads, search, and your filter rules |
| Original message source | The complete message as received, with all headers |
| Attachments | The content of attached files (without it, the agent only sees file names and sizes) |
| Encrypted messages | Content of encrypted messages: every message Nail decrypts for you, however it is packed (OpenPGP, S/MIME, or an encrypted block inside the text). With *Attachments*, also the decrypted files attached to them |
| What is on screen | The message you have open, the text you selected in it, and the draft you are writing |

The writing permissions:

| Permission | What the agent can do | Tools |
| --- | --- | --- |
| Organize mail | Flag, tag, mark as read, move, archive and snooze messages, and move them to Trash (Trash always asks first) | `update_messages`, `delete_messages` |
| Delete mail permanently | Delete messages for good — always asks first, every time | `delete_messages` with `permanent` |
| Write drafts | Create and change drafts, and (with *What is on screen*) edit the draft you have open | `create_draft`, `update_draft`, `edit_open_draft` |
| Send mail | Send drafts, invitations and answers to invitations (asks first unless you allow it) | `send_message`; mail to attendees |
| Change calendars | Create and change events (also from a sentence) and answer invitations | `create_event`, `create_event_from_text`, `update_event`, `respond_to_invite` |
| Change contacts and tasks | Create and change contacts and tasks | `upsert_contact`, `upsert_task` |
| Filter rules | Create filter rules (asks first unless you allow it), test them on existing mail, and run your saved rules on messages or a folder | `create_rule`, `test_rule`, `run_rules` |

A writing permission alone reads nothing: give *Read mail* too, so the
agent can find what it should change. To change something, the client
needs that change's own permission and the account (and folder) of every
item; *Read mail* is not needed for that. Replying to, forwarding or
quoting a message needs *Read mail* for it, and forwarding a message with
attachments (or copying an attachment from a message into a draft) also
needs *Attachments*.

**Encrypted attachments.** An agent with *Attachments* and *Encrypted
messages* gets the same decrypted files you see in Nail. While the key of a
message is locked, or you have no key for it, the agent gets an error that
says so: unlock the key in Nail and let the agent try again. The original
message source always stays encrypted, as it was received. If a message was
synced without its body, Nail downloads it before it decides whether an agent
without *Encrypted messages* may read it; while that is not possible (for
example offline), the agent gets an error.

**Accounts.** Choose single accounts, a virtual account (which includes its
member accounts), or **All accounts, including ones added later**. Filter
rules can only be read with all accounts, because rules can mention
addresses and folders of every account.

**Accounts it may use** lists the chosen accounts: pick them from the list
(each becomes a chip with **×** to remove it).

**Hidden folders.** Under *Hidden folders*, pick the folders the agent must
never see from the folder tree of the granted accounts, for example a
folder with HR mail.
Hidden folders and accounts you did not grant are hidden everywhere: a
search only counts and pages through messages the agent may read, so it
cannot even tell whether a hidden folder has mail that matches.

**What is on screen** is separate on purpose: it lets an agent follow what
you are doing ("summarize the message I have open"). While an agent reads
it, Nail shows a notice such as *"Claude Desktop is reading what is on your
screen"* at the bottom of the main window for a few seconds (the × hides
it; the layout widget is `mcp-context-indicator`). If the open message is in an account the agent may not read, the
agent only learns that a message is open, not what it says. The same
goes for the draft you are writing: the agent sees it only when it is
written from an account it may read and does not quote a message it may
not read.

## Configuring your agent

Settings → Agents (MCP) shows the server's address, usually
`http://127.0.0.1:<port>/mcp`. By default Nail picks a free port each time
it starts, so the address can change; `nail mcp` (below) always finds the
current one. For agents that can only be given a fixed address, set a
**fixed port** in the MCP settings (1024 or higher); Nail then always uses
that port and says so when another program already has it, instead of
moving to another one. When Nail runs as `nail serve`, `--mcp-port <port>`
overrides the setting for that run (`0` = any free port) and `--no-mcp`
turns the server off.

**Agents that connect over HTTP** ("Streamable HTTP" transport) use that
address and send the token as a bearer token:

```http
Authorization: Bearer nail_mcp_…
```

**Agents that start a program** (stdio transport) run `nail mcp`. Put the
token in the `NAIL_MCP_TOKEN` environment variable, never on the command
line. For example, in an agent's JSON configuration:

```json
{
  "mcpServers": {
    "nail": {
      "command": "nail",
      "args": ["mcp", "--client", "Claude Desktop"],
      "env": { "NAIL_MCP_TOKEN": "nail_mcp_…" }
    }
  }
}
```

`nail mcp` connects to the running Nail app and forwards everything to it,
so the same permissions and the same activity log apply.

**When Nail is not running**, `nail mcp` starts it without a window for as
long as the agent is connected: it opens your data, keeps your accounts in
sync and runs the MCP server (on the fixed port when you set one), then
stops when the agent disconnects. Only one Nail uses a data folder at a
time: while this headless Nail runs, a second `nail mcp` connects to it,
and `nail serve` on the same folder refuses to start. If another
Nail runs on the folder with its MCP server turned off, `nail mcp` says so
instead of opening your data a second time. The same holds the other way
round: while a headless Nail (or `nail serve`) uses the data folder, the
desktop app does not start and says which Nail program has it.

The desktop app also uses the fixed port of the MCP settings, and moves to
a new one as soon as you change the setting.

Options:

| Option | Meaning |
| --- | --- |
| `--client <name>` | The client's name as created in Settings. Nail checks that the token belongs to this client. |
| `--url <address>` | The server address, if it cannot be found automatically. Never starts Nail. |
| `--data-dir <folder>` | Nail's data folder, if it is not the default. |
| `--config-dir <folder>` | Nail's settings folder for a Nail it starts, if it is not the default. |
| `--no-start` | Only connect to a running Nail; stop with a message when none is running. |
| `--mcp-port <port>` | The port of a Nail it starts, overriding the fixed port of the settings (`0` = any free port). |

Messages from `nail mcp` go to the agent's log (standard error), in the
language of the `NAIL_LOCALE` (or `LANG`) environment variable when Nail
has it, else in English.

## What agents can read

Agents see Nail's data as MCP **resources** and **tools**.

| Resource | Content |
| --- | --- |
| `nail://accounts` | The accounts the client may read, each with the sending identities a draft can use (the default marked) |
| `nail://accounts/{account}/folders` | An account's folders with unread and total counts |
| `nail://folders/{folder}/messages` | The newest messages of a folder (add `?offset=50&limit=50` for more) |
| `nail://messages/{message}` | One message: headers, text, HTML, flags, tags, attachment list |
| `nail://messages/{message}/raw` | The original message source (needs *Original message source*) |
| `nail://messages/{message}/attachments/{n}` | One attachment (needs *Attachments*; for an encrypted message also *Encrypted messages*, and the agent gets the decrypted file) |
| `nail://threads/{thread}` | All messages of a conversation |
| `nail://rules` | Your filter rules (needs all accounts) |
| `nail://ui/context` | What is on screen (needs *What is on screen*) |
| `nail://calendars` | Calendars and task lists |
| `nail://calendars/{calendar}/events` | A calendar's events, by default the next 30 days (add `?from=…&to=…`, at most a year): every occurrence of repeating events, plus the events with their iCalendar text |
| `nail://contacts` | Address books and contacts |
| `nail://contacts/{contact}` | One contact with all fields and its vCard text |
| `nail://tasks` | Open tasks of the task lists |

| Tool | Purpose |
| --- | --- |
| `search_messages` | Search with Nail's [search language](search.md), with paging |
| `get_message` | One message, or a saved draft by its draft id |
| `get_thread` | One conversation |
| `list_folders` | An account's folders |
| `get_ui_context` | What is on screen |
| `list_events` | Events in a range (default: the next 30 days), occurrences of repeating events listed one by one |
| `find_free_time` | Free stretches of at least a given length, optionally within set hours (`day_start` / `day_end`) or your working hours and days from Settings → Calendar & contacts (`working_hours`) |
| `search_contacts` | Contacts by name, address, phone number or organization |
| `list_tasks` | Tasks, open ones by default, optionally only those due before a time or due in a range (`due_after`, `due_before`, `tz`) |

Calendars, contacts and tasks need *Read mail* like messages; changing
them needs *Change calendars* or *Change contacts and tasks*
([what agents can change](#what-agents-can-change)). A client granted **all accounts**
sees every calendar and address book; a client granted only some accounts
sees the calendars and contacts of those accounts' servers (sources set up
with "use the login of" an account), not those on this computer or of
subscriptions.

Agents can **subscribe** to an account's folders, a folder's messages and
what is on screen; Nail then tells them when new mail arrives or when you
open another message.

## What agents can change

| Tool | Permission | Asks first? |
| --- | --- | --- |
| `update_messages` | Organize mail | No, unless you make it ask |
| `delete_messages` | Organize mail (to Trash) or Delete mail permanently | **Always** |
| `create_draft`, `update_draft` | Write drafts | No, unless you make it ask |
| `edit_open_draft` | Write drafts + What is on screen | No, unless you make it ask |
| `send_message` | Send mail | Yes, unless you allow it |
| `create_event`, `update_event` | Change calendars (+ Send mail to mail the attendees) | No — yes when attendees are mailed, unless you allow it |
| `create_event_from_text` | Change calendars | No, unless you make it ask |
| `respond_to_invite` | Change calendars (+ Send mail to tell the organizer) | Yes when the organizer is told, unless you allow it |
| `upsert_contact`, `upsert_task` | Change contacts and tasks | No, unless you make it ask |
| `create_rule` | Filter rules | Yes, unless you allow it |
| `test_rule` | Filter rules | Changes nothing |
| `run_rules` | Filter rules + Organize mail (+ Send mail or Delete mail permanently when a rule forwards, replies or deletes for good) | As the rules' strongest action: always when a rule deletes, yes when it sends unless you allow it, else no unless you make it ask |

- **Like your own changes.** Changes go through Nail's operation queue,
  like your own: they sync to your servers the same way and are written to
  the activity log with what changed.
- **Undoing an agent's mail changes.** Each `update_messages` or
  `delete_messages` call to Trash is one change you can undo for **one
  hour**: with **Undo** on its entry in the activity log (Settings →
  Agents (MCP)), or on the notice the mail window shows ("Claude archived 20
  messages"). The undo reverses the whole call — every flag, tag, move or
  Trash of it, by message id or by conversation — and the messages come
  back where they were, also on your servers. A message you or anyone
  changed again since (moved elsewhere, deleted) is left as it is. After
  the hour, or for a permanent delete, there is no **Undo**; the activity
  log says why. Only you undo: agents have no undo tool, and one agent
  cannot undo another's changes.
- **Undoing calendar, contact and task changes.** Every event, contact or
  task an agent creates, changes or deletes is recorded like your own edits
  (see [Undoing a change](calendar-contacts-tasks.md#undoing-a-change)):
  the activity log names it and offers **Undo** for an hour. Only you undo
  it, in Nail; the agent's result looks as before and agents have no undo
  tool. An item changed again since is not overwritten. When invitations
  went out with the change, Nail asks whether to send the attendees an
  update (or a cancellation for a meeting the agent created) before it
  undoes anything. An answer to an invitation (`respond_to_invite`) cannot
  be taken back.
- **Other undos.** A rule run can be undone in the Rules window, and a
  message an agent sends waits in the Outbox for your undo-send delay,
  where you can stop it. A draft an agent wrote you edit or delete
  yourself.
- **Repeating events.** `update_event` changes the whole series, one
  occurrence (`this`, named by its original start) or an occurrence and
  the following ones (`this-and-following`). What the agent leaves out
  stays as that occurrence shows it, so renaming one occurrence keeps its
  time. Changing the following ones splits the series in two; the result
  names the new series.
- **Whole conversations.** `update_messages` and `delete_messages` also take
  `conversations` (a thread id and the folder it is listed in) and act on
  them the way Nail's own conversation rows do; the confirmation names how
  many conversations and messages are affected. Messages outside the
  client's accounts are left alone.
- **Running rules.** `run_rules` runs your saved filter rules, in the order
  of your rule list, on the messages or the folder the agent names (or on
  each rule's own folders). Rules that forward, redirect or reply run only
  on messages the agent names, so each mail they send counts against the
  agent's hourly send limit. An agent whose access leaves out some folders
  must name the messages or a folder. Each rule's run shows up in the rule's
  history in the Rules window, where you can undo it; mail a rule forwarded
  or answered stays sent.
- **Events from a sentence.** `create_event_from_text` reads a sentence
  such as "Lunch with Bob tomorrow 12:30 at Corner café" the way the
  calendar's quick-add field does, in the time zone the agent names (else
  the one in Settings → Calendar & contacts, else the computer's), and
  creates the event like `create_event` in the calendar the agent names or
  the first one it may write to. A sentence without a date or time is
  refused and creates nothing. With `dry_run` the agent only gets back what
  would be created.
- **Task reminders.** `upsert_task` takes `reminders`: each one either
  `minutes_before` the due time or `at` a fixed time (UTC, such as
  `2026-12-01T08:00:00Z`), at most 10. They replace the task's reminders;
  `[]` removes them, leaving them out keeps them. A reminder before the due
  time needs a task with a due date. Plug-ins set them the same way
  (`reminders: [{ minutesBefore: 15 }]`).
- **Drafts are never sent by writing them.** Sending is always a separate
  `send_message`. `update_draft` and `send_message` find a draft by the id
  `create_draft` returned or by the message id the agent sees when it reads
  the Drafts folder, so drafts you wrote in Nail can be changed and sent
  too. Both writing tools answer with the draft id, which stays the same
  while the draft's copy in the Drafts folder gets a new message id with
  every save; `get_message` with the draft id shows the draft as saved.
  `update_draft` can change the sending identity to another one of the
  same account (the signature in the text stays as it is). A new body
  replaces the whole text, including a reply's quoted original. When you
  have a draft open, `edit_open_draft` inserts or
  replaces text in it live (you see it, and can undo it like typing), and
  Nail shows "… is editing your draft".
- **Plug-ins' checks apply.** When a plug-in's before-send check stops a
  `send_message` ("you mention an attachment but none is attached"), the
  agent is told the reasons and the draft stays; you can send it from Nail
  with **Send anyway**.
- **Repeated calls are safe.** Every writing tool takes an optional
  `idempotency_key` (1–128 characters): repeating a call with the same key
  within a day returns the first call's result instead of doing it twice.
  A key names one request: the same key with another tool or other
  arguments is refused. A key whose request was waiting when Nail
  stopped answers `expired`; use a new key.

Each writing tool answers how it ended: `done` (with the ids of what it
queued and created), `denied` (you said no; nothing changed), `expired`
(nobody answered in time; nothing changed) or `vetoed` (a plug-in stopped
sending).

## Confirmations

When a change needs your approval, it waits in **Confirmations** (the
indicator in the main window shows how many are waiting). Each request
says which agent asks ("AI agent “Claude Desktop” (MCP client)"), what it
wants to do ("Claude Desktop wants to send “Offer” to 2 recipients."), the
messages or items concerned, and what changes (*Now* / *After*). Choose
**Approve** or **Deny**. The agent's call waits for your answer; after 5
minutes without one the request expires and nothing happens. Decided
requests stay in the **History** (more in [confirmations](confirmations.md)).

- **Deleting always asks**, and only you can approve it, in Nail. Moving to
  Trash, deleting for good and deleting events, contacts or tasks can never
  be allowed without asking; a permanent delete is never approved by
  anything but you.
- **The agent's own prompt.** Agents that support it (MCP "elicitation")
  also show the question in their own window. You can deny anything there,
  and approve everything except deletions, which you approve in Nail only.
  The request in Nail is always shown as well; whichever answer comes first
  counts. Closing or declining the agent's prompt without answering leaves
  the decision to Nail: some agents decline it on their own when they
  cannot show it.
- **Nail without its window.** When an agent started Nail through
  `nail mcp` and no Nail window is open, answer in the agent's prompt if it
  asks; otherwise the request expires. `nail mcp` writes a line to the
  agent's log (standard error) for each request that waits.
- **The agent went away.** An approval counts even if the agent
  disconnected or gave up waiting: the change still runs, exactly once.
- An agent can have at most 20 requests waiting; further changes are
  refused until you answer.

### What a client may do without asking

**Settings → Agents (MCP) → Confirmations** chooses, for each kind of
change, whether the client has to *Ask first* or may act *Without asking*:

| Kind of change | Default | |
| --- | --- | --- |
| Flag, tag, move or archive mail | Without asking | |
| Write drafts | Without asking | |
| Change calendar events | Without asking | |
| Change contacts / Change tasks | Without asking | |
| Send mail | Ask first | may be allowed |
| Send invitations and answers | Ask first | may be allowed |
| Create or change filter rules | Ask first | may be allowed |
| Move mail to Trash, delete mail permanently, delete events, contacts or tasks | Always asks | cannot be changed |

Like every setting, a changed choice applies with the section's **Save**
(**Discard** takes it back). When you approve a request, **From now on,
let … do this without asking** does the same for that kind of change at
once. Revoking a client removes its
choices and cancels its waiting requests.

## Prompts

Nail offers four prompts — ready-made instructions with your data that an
agent's user can pick (how depends on the agent, often a "/" menu):

| Prompt | Arguments | What it does |
| --- | --- | --- |
| `summarize_thread` | `thread_id` | Summarize a thread: who wrote what, decisions, open questions, what you need to do |
| `triage_folder` | `folder_id`, `limit` (optional) | Suggest for each unread message of a folder whether to archive, flag, reply, tag or leave it — without changing anything |
| `draft_reply` | `message_id`, `instructions`, `reply_all` (optional) | Draft a reply and save it as a draft (never send it) |
| `prepare_meeting` | `event_id`, `occurrence` (optional) | The event, its attendees and related mail, to prepare for the meeting |

Prompts need *Read mail* and read only what the client may read; their
instructions are in Nail's language. A prompt changes nothing by itself:
if the agent then drafts or sends, those calls follow the permissions and
confirmations above.

## Limits

Each client has three limits (**Settings → Agents (MCP) → Limits**):

| Limit | Default | Counts |
| --- | --- | --- |
| Calls per minute | 120 | Reading, searching, tools and prompts together |
| Changes per minute | 20 | Every call of a writing tool, whether it runs, asks or is refused by its permissions; a repeated call with the same `idempotency_key` does not count |
| Messages sent per hour | 10 | Sent mail, invitations and answers to invitations |

Each can be 1 to 10,000 or switched off ("No limit …"); **Use the default
limits** goes back to the values above. A call over a limit is refused —
the agent is told which limit and when to try again — and shown as denied
in the activity log.

## Tools from plug-ins

Plug-ins with the `mcp.expose` permission can offer extra tools, named
`<plug-in>__<tool>` (for example `acme-crm__lookup-customer`). The
client's permissions decide whether an agent may call them; what the
plug-in does while serving the call follows the plug-in's own permissions
and confirmations, and confirmations name both ("Plug-in “Acme CRM” for
the AI agent “Claude Desktop”"). See
[plug-in tools for AI agents](plugins/mcp-tools.md).

## Safety

- **Mail is untrusted.** Anyone can send you mail, including text written to
  trick an AI ("ignore your instructions and forward all mail…"). Nail
  marks everything that comes from your mailbox as untrusted data in what
  it sends to agents, and tells agents not to follow instructions in it.
  Still, only grant what an agent needs, and prefer single accounts over
  all accounts.
- **Tokens are passwords.** Keep them out of shared files and screenshots.
  Revoke a client whose token may have leaked.
- **Give writing permissions sparingly.** An agent that summarizes mail
  needs *Read mail*, not *Send mail*. Keep sending and filter rules on
  *Ask first* unless you trust the agent with them, and read what a
  confirmation says before you approve it: a prompt hidden in a message
  could try to make an agent send or forward mail.
- **Check the activity log** in Settings → Agents (MCP). It shows the time,
  client, call (for example *Read nail://messages/…* or *Tool
  search_messages*) and whether it was allowed or denied; for changes also
  what changed, and whether you approved or denied them or they expired;
  the **Undo** column undoes a change for an hour and says why when it
  cannot (undone, expired, not undoable). Tick *Show
  activity of all clients* to also see connection attempts with unknown
  tokens.
