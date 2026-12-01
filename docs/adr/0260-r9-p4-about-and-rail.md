# 0260 — R9 P4: About Nail, the account menu and the rail

Status: accepted (2026-12-01)

## Context

The R9 plan (`docs/plan.md` section 10, "Scope decisions for R9") and the contract (ADR 0259) decided a compact
About window, an account menu that holds the accounts and Nail's own items, and visible states for the navigation
rail, after a UX review of the rail found invisible hover and pressed states, an account button unlike the other
rail items, a fixed divider drawn as a splitter, a native `title` as the only tooltip and eight Tab stops. This
ADR records how P4 built it and where it deviates from the plan.

## Decision

1. **About facts in the core.** `desktop.rs` `about_facts` fills `os` (`desktop/about.rs`: the Windows registry's
   `ProductName`, `DisplayVersion`, build and `UBR`, with "Windows 11" for builds from 22000 on; `/etc/os-release`
   on Linux; `SystemVersion.plist` on macOS; read once per process, never from the network) and `components` (the
   Client API's protocol version and the database schema version, named `Nail Client API` and `Nail database`).
2. **About window.** One component (`ui/src/features/system/AboutNail.tsx`) for the dialog `about-nail` (about
   480 × 520) and the new widget `about-nail` (Settings → General → About Nail). The facts, the "Copy details" text
   and the links all come from `about.ts`, so they never disagree. Web mode keeps the desktop rows and marks them
   "Desktop app only"; a remote session's missing data folder is left out. The footer follows ADR 0239: Copy
   details (secondary; "Copied" in a live region) and Close (cancel). Links go through `OpenLink`.
3. **Links.** What's new and the third-party licences open the release of the running version
   (`<repository>/releases/tag/v<version>`): its notes, and the CycloneDX SBOMs the release build attaches
   (`scripts/sbom.mjs`). The licence opens `LICENSE` at the build's commit (else the version's tag). An in-app list
   of third-party licences needs a field in `AboutFacts` generated at build time; it is left to a follow-up.
4. **Account menu.** The account radios (built at run time), then the layout menu `context:nav-rail.account`
   (`defaults/layout.kdl`: Accounts…, Add account | What's new, Check for updates, About Nail), without actions
   that do not apply. The plan named it `rail:account`; the layout grammar only accepts `app` and
   `context:<part>`, so the menu is the account button's part menu, which also opens on a right-click on the
   button. **Check for updates** is hidden once the About facts say a server serves the UI (`host: "server"`);
   there is no `PlatformFeature` for the updater.
5. **Rail states.** Tokens `rail-hover` = `color-mix(in srgb, $color.fg 9%, $color.rail)` and `rail-pressed`
   (5 %), High contrast `#262626` / `#141414` plus a 1 px `fg` border on hover. The plan proposed 7 % and 4 %;
   measured, 7 % gives only 1.14 : 1 in the light themes, below the guard of 1.15 : 1
   (`theme_contrast.rs` `rail_states_stand_out_from_the_rail`, every built-in theme and mode). The selected view
   keeps `accent-soft` and gets a 3 × 16 px accent pill on the rail's edge; under `forced-colors` the pill is
   `Highlight` and hover draws a `CanvasText` outline.
6. **Account button.** The rail items' box, radius, states and cursor, the avatar inside: "All accounts" as a group
   icon on a `bg-raised` disk with a `border` ring (an `fg` ring in High contrast), a real account as its initials
   in its folder-pane colour (`accountTags`), not the accent. Its name says it holds more than accounts
   ("Work — accounts and Nail").
7. **Keyboard and tooltip.** One Tab stop (the shown view's button; the first button without one); arrows move.
   The rail's own tooltip (`nav-rail.tooltip`, beside the rail, on hover and focus, Escape hides it); the shortcut
   is the button's description (`aria-describedby`) and `aria-keyshortcuts`; no `title`.
8. **Cursor token.** A new token category `cursor` (`nail-config` `css.rs`), `cursor "action" "pointer"` in the base
   theme; every former `cursor "pointer"` of `defaults/theme.kdl` is `$cursor.action`, the rail uses it, and
   disabled controls keep the arrow (`[data-part]:disabled`, `[aria-disabled="true"]` in the shell skin).
9. **Fixed divider.** A split with `resizable=#false` renders no `split.divider` at all (`LayoutRenderer`).

## Consequences

- The default layout and theme fixtures (`crates/nail-api/fixtures/default-layout.json`, `default-theme.json`) and
  the menus vectors must be regenerated after the rebase (`NAIL_UPDATE_SNAPSHOTS=1`); until then
  `defaults::default_*_matches_the_fixture` fail.
- The theme schema's description of the token categories (`nail_api::config::theme`) should name `cursor`.
- The install and data folders have no **Open** button yet: there is no request that opens a folder.
