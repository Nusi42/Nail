# 0257 — MCP mail tools: round trips through the real core, reused keys, truthful descriptions

Status: accepted (2026-12-01)

## Context

Almost all MCP tests ran against the `nail-mcp` test fake, which hid round-trip bugs (ADR 0256). The mail side of the
server is now also tested end to end: `crates/nail-core/tests/mcp_mail.rs` drives every mail resource, read tool,
mail write and the mail prompts through a real MCP client against the `demo-multi` mock servers, and checks what the
core, the Client API and the mock IMAP / SMTP servers then hold. Most of it held. Three things did not:

1. **A reused idempotency key replayed the wrong request.** The user guide (`mcp.md`, `confirmations.md`) says the
   same key with other arguments is refused. That was true only while the first call waited for a confirmation. Once
   a call had finished, the same key with other arguments (another subject, other messages) returned the first call's
   result: the agent believed the second request was done although nothing ran.
2. **`update_messages` claimed to be undoable.** Its description, the server instructions and the user guide said
   every agent change is undoable. It is not: changes named by message id run as per-message requests, which have no
   undo (ADR 0164); changes of conversations record a batch only the agent's own actor may undo, and no tool undoes
   it. Only rule runs (Rules window) and sends (the undo-send delay in the Outbox) can be undone by the user.
3. **`forward_message_id` claimed an "attachment-free inline forward".** A forward carries the original's
   attachments, and the tool asks for the attachments grant for them.

## Decision

1. **An idempotency key names one request, also after it finished.** The result is remembered with a digest of the
   call's arguments without the key (`nail_store::mcp_request_digest`: SHA-256 of the JSON with sorted object keys).
   A later call with the same key and other arguments answers `conflict` ("the idempotency_key was used for another
   … request") and runs nothing; the same arguments repeat the first result as before. Results remembered before
   this change (at most a day old) count as the same request. No schema change: the digest is stored with the result
   in the existing sealed `mcp_idempotency.result`.
2. **Descriptions say what is true.** `update_messages` says there is no undo and a change is reversed with the
   opposite one, and that a moved message keeps its id (the tests show it). The server instructions name what the
   user can undo (rule runs, sends). `create_draft` and `forward_message_id` say a forward carries the attachments.
   `McpWriteResult::Done::created` lists every kind of id it carries (also the outbox entry of a send and rule runs).
   The user guide's "Everything is undoable" becomes what users can undo and how to reverse the rest.
3. **Undo of agent writes stays a known gap** (backlog, "MCP and agents"): design.md promises that every MCP write is
   undoable. Closing it needs an undo the user can reach (an undo per agent change in the activity log, or the batch
   undo opened to the local user) and is a feature of its own. Until then the settings text `mcp-grant-write-intro`
   and the plug-in guides still say changes can be undone; they change with that feature.
4. **Real-core tests for the mail side.** `mcp_mail.rs` (focused tests, each with its own fixture) shares the MCP
   client helpers and the `McpFixture` (synced `demo-multi` plus the core's MCP server) in
   `crates/nail-core/tests/common/mcp.rs` with `mcp_drafts.rs`. The PIM side has its own file.
