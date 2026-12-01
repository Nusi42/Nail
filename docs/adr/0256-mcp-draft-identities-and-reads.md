# 0256 — MCP: sending identities, identity changes and reading drafts by their id

Status: accepted (2026-12-01)

## Context

A report against 0.8.12 found four gaps in the MCP draft tools. `create_draft` takes an `identity_id` "from
`nail://accounts`", but that resource listed no identities. `update_draft` could not change a draft's identity, so a
wrong one meant a second draft. After `update_draft` a read of the draft's message id showed the old text until the
server copy was replaced, and the replacement got a new message id; clients took that as a failed update and wrote
duplicates. A new `body` on a reply draft silently dropped the quoted original.

Running the tools against the real core (not the test fake) also showed that `update_draft` overflowed a 2 MB thread
stack in a debug build: `Service::handle`'s future is large and was polled inline below the MCP server's futures.

## Decision

1. **Identities in `nail://accounts`.** Each granted account lists its identities (`id`, `email`, `name`,
   `default`). The default is the account's first identity, decided by `nail_api::accounts::default_identity_of`,
   which `AccountConfig::default_identity` uses too. The read grant is enough.
2. **`update_draft` takes `identity_id`.** It must be an identity of the draft's own account; an account the client
   is not granted is `denied`, another granted account is `invalid_request` (a draft does not move between
   accounts). The body is not touched, so a signature in it is not swapped. The confirmation shows a *From* line.
   Plug-ins get the same field (`identityId` in `PluginDraftChanges`).
3. **Drafts are read by their stable id.** Write results carry `draft_id` (`draftId` for plug-ins) for
   `create_draft` and `update_draft`. `get_message` accepts a draft id and answers with the draft as stored now
   (identity, recipients, subject, format, body, attachments), behind the same checks as writing it
   (`Shared::granted_draft`: identity's account granted, a quoted original readable) plus the read grant. A read of
   Nail's server copy of a draft adds `draft_id` and a note that the copy may lag and changes its id.
4. **The body replaces everything; the description says so.** No `keep_quote` flag: where the quote ends in an
   edited body is not something the core can know reliably. The `update_draft` description and the argument's
   documentation state that a new body replaces the quoted original and the signature, and that the client reads
   the draft first to keep them.
5. **`McpCore` boxes `Service::handle`.** Requests and writes from MCP clients and plug-ins run the core's future on
   the heap.
6. **Real-core MCP tests.** `crates/nail-core/tests/mcp_drafts.rs` runs the draft tools through a real MCP client
   against `demo-multi`; the fake-backed suite in `nail-mcp` covers the refusals.
