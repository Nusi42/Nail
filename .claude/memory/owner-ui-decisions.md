---
name: owner-ui-decisions
description: "UI decisions: no fit-to-width for wide HTML mail (the horizontal scrollbar stays); the accent override is ignored in High contrast; invitations already in the mailbox at the first sync are not applied"
metadata:
  type: project
---

- **Wide HTML mail:** no fit-to-width scaling. A newsletter wider than the reader keeps its horizontal scrollbar;
  decided as acceptable. Do not propose zoom-to-fit again unless the maintainer asks.
- **Accent in High contrast:** the user's accent override is ignored while the active theme's kind is high contrast
  (fixed, Follow Windows, user themes extending it); `theme.kdl` keeps it, Settings → Appearance disables the accent
  with a note (ADR 0161, `accent_ignored` / `accentIgnored`).
- **Invitations in mail of the first sync:** mail found when a folder is synced for the first time (a new account,
  or a folder the server reset) is old mail: no rules, notifications, junk check, plug-in hooks or automatic
  invitation handling (`crates/nail-core/src/sync.rs`, arrivals need a known folder state). An invitation already
  in the inbox then is not put in the calendar by itself; its card still works when the mail is opened. Decided
  2026-12-01 to keep this, like other IMAP clients; do not add a back-fill unless the maintainer asks.

**Why:** decisions on the P1 / P2 human-gate questions and on a question raised by the MCP calendar tests.
**How to apply:** treat them as settled; changes need the maintainer's approval.

Related: [[r4-status]]
