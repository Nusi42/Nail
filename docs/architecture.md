# Architecture and code map

Where things live and the cross-cutting decisions every milestone added. What to build is in
[`design.md`](design.md), the state and the current wave in [`plan.md`](plan.md), the reasons in
[`adr/`](adr/), the commands and test conventions in [`dev-setup.md`](dev-setup.md). Keep this file current: a
new crate, module, request family or convention updates it in the same commit.

## Core facts

- The contract lives in `crates/nail-api`; its fixtures `fixtures/default-{theme,layout}.json` describe the default UI. See ADRs 0002 (protocol) and 0003 (config models, part/DOM conventions).
- `nail-core::Service` is the single entry point for every transport (ADR 0009): add a `Request` variant → handle it in `Service::dispatch` → `npm run gen:api`.
- `nail serve` prints only its URL on stdout; logs go to stderr (`NAIL_LOG`) and, redacted, to `<data-dir>/logs/app.log` (ADR 0190; the desktop app too). Data dir: `nail.sqlite3` + `blobs/`; config dir: `theme.kdl`, `layout.kdl`, `accounts.kdl`. With `--seed` and no `--data-dir` / `--config-dir` it uses a temporary directory, never the real profile.
- `nail serve` and the desktop app start the MCP server (the settings' fixed port; `--mcp-port`,
  `--no-mcp` for serve); the endpoint is in `<data-dir>/mcp-endpoint.json`. `nail serve` and seeded
  runs never open an editor (`open_editor`). One process per data directory (`DataDirLock`: serve,
  desktop, headless `nail mcp`).

## Code map

```text
crates/nail-api        shared types + Request/Response/Event protocol (ts-rs → ui/src/api/generated);
                       engine traits (SecretStore, OutgoingTransport, AccessTokenProvider; Rust only);
                       M1b: rich drafts, rules, mcp, context (UI context), customize (ADR 0022);
                       M2a: security (message security, keys, recipient keys, SendCrypto,
                       auth results, warnings, vault, settings; ADR 0029)
                       M2b: remote (remote-UI settings / status, users, passkeys, devices,
                       sessions, pairing codes, RemoteGrant, audit, the POST /api/auth login
                       protocol), remote_content (allow-lists, nail-proxy: URLs) (ADR 0036);
                       launch (LaunchRequest / MailtoLink: mailto: and opened files; ADR 0041)
                       M2c: localized (LocalizedMessage = Fluent id + args; every English
                       diagnostic has an optional `localized` sibling), sieve (ManageSieve
                       settings, rule placement, vacation), triage (junk, snooze,
                       notifications), sync (folder sync policy, body state), menus
                       (context menus resolved from the layout) (ADR 0043)
                       M2d: plugins (manifest + validation, permissions / grants, the
                       declarative UI component set `PluginUiNode` + validate_tree, dialogs,
                       notifications, command contexts, the plug-in mail view, admin types);
                       export_plugin_typescript → packages/plugin-api/src/generated (ADR 0050)
                       M3a: pim (PimTime, calendars / events as series + overrides + EditScope,
                       recurrence, attendees, alarms, contacts vCard 3/4, groups, merge links,
                       tasks, reminders, sources = PimSourceConfig in AccountsConfig.pim_sources,
                       import, read-only MCP payloads; issues() + pim-issue-* ids) (ADR 0058);
                       WP75: EventOverride.this_and_future, plugins::PluginCalendarEvent (ADR 0063)
                       M3b: scheduling (ItipMethod, Invitation card on MessageBody.invitation, targets,
                       answers / counters / organizer requests, SchedulingSettings, free/busy +
                       BusyPeriod::merge), gmail (IncomingServer::Gmail + GmailOptions, GmailFolder /
                       LabelChange mapping, categories, labels, MessageSummary.gmail); engine.rs:
                       MailApiEngine, AdaptivePoll, FreeBusyProvider, EngineError::retry_after_secs (ADR 0065);
                       WP85: AutomaticMail::Itip (prepared iMIP mail), DiscoverySource::Provider (ADR 0070)
                       M3c: exchange (IncomingServer::Exchange + ExchangeOptions engine graph / ews,
                       AuthConfig::Windows + SspiPackage, MailProtocol graph / ews, shared / delegate
                       mailboxes, categories + CategoryColor, Focused Inbox on MessageSummary.exchange,
                       rules.rs inbox rules, oof.rs automatic replies, rooms, Calendar / AddressBook
                       `.exchange`, PimSourceKind::Exchange `exchange:<account>`, status, ExchangeChanged);
                       exchange/engine.rs ExchangeEngine (mail per folder + settings + directory + PIM +
                       free/busy + sending) and NegotiateAuth; exchange/pim.rs provider-neutral Exchange
                       item shapes (ADR 0072)
                       M4a: agents (ActionKind, ActionPolicy ask / allow — destructive kinds always ask,
                       Confirmation + NewConfirmation, ConfirmationSource nail / elicitation / system),
                       mcp/tools.rs (MCP_TOOLS table, write-tool argument structs, McpWriteResult;
                       feature `json-schema` = schemars JsonSchema, enabled by nail-mcp), mcp/prompts.rs
                       (McpPrompt), McpRateLimits on McpClient; plugins: write / hook permissions,
                       hooks.rs (hook defs, results, vetoes, banners / badges, stats), extensions.rs
                       (composer actions, Markdown blocks, previews, attachment / link actions, MCP tools,
                       ComposerEdit), jobs.rs (CronSchedule, events, job status, PluginActivity) (ADR 0079)
                       M4b: desktop (InstallationInfo + registry facts, UpdateSettings / UpdateState /
                       UpdateStatus::compose (policy wins), DesktopSettings, DefaultAppsStatus, FirstRunState,
                       UiEndpointFile + dev-endpoint allow-list, DesktopHost trait + DesktopNotifier), mapi
                       (MapiMessage / MapiResult codes, pipe name + frames, registry, DLL paths);
                       LaunchRequest::ComposeDraft (ADR 0087)
                       M4c (ADR 0094): labels.rs (`labeled_enum!`: wire name + Fluent id + ALL),
                       portability (import sources / export targets, jobs, JobProgress / JobReport, ItemIssue,
                       Thunderbird AccountProposal / RuleProposal, LOCAL_FOLDERS_ACCOUNT_ID), backup (items,
                       `.nailbackup` format constants, manifest, RestorePlan / RestoreReport), recovery (recovery-key
                       text form), smartcard (PKCS#11 settings, tokens, PinPrompt, PinSource), palette (recent
                       actions), print (PrintTarget / PrintOptions / PrintJob), diagnostics (items, redactions,
                       manifest); desktop PathPick + DesktopHost pick_path / print_to_pdf / print_view_ready;
                       accounts SendAs / SendingMailbox; OutgoingTransport::send_with_progress
                       M5a (ADR 0102): appearance.rs (ThemeInfo / kinds / sources, AppearanceSettings = the
                       user's theme.kdl `extends` + `appearance` node, ThemeOverrides font-size / radius / accent,
                       active_theme rule, Density, token schema token_schema(), SystemAppearanceSource +
                       ManualSystemAppearance), icons.rs (Lucide BUNDLED_ICONS, LEGACY_ICON_NAMES, lucide_name;
                       fixtures/icons.json); ResolvedTheme.density, token variant `compact`
                       M5b (ADR 0109): config/layout.rs views (ViewDef: a view shows a layout window), default_view,
                       rail (RailItem, BadgeSource unread / confirmations), settings (SettingsGroup / SettingsSection
                       with a node tree), toolbar overflow (ToolbarItem::Action rank / display, ToolbarItem::More,
                       toolbar_settings hide_disabled / overflow), MenuItem::Header (+ ResolvedMenuEntry::Header);
                       views.rs (view ids, widget kinds nav-rail / view-host / settings-page / list-header, view /
                       settings / list / folder actions, ListFilter, FavoriteFolder, FolderPaneSectionKind,
                       folder_pane_sections, account_color_slot, overflow_order, step_view, UI-state keys); ui_state.rs
                       (`ui-state.json` keys / limits, UiStateIssue); GetUiState / SetUiState → UiState, UiStateChanged
                       M5c (ADR 0116): windows.rs (window ids `<kind>[:<instance>]`, WindowSpec modal / resizable /
                       sizes / pop_out / instances, DEFAULT_ / CONFIRMATION_WINDOW_SPEC, WindowFrame = `window` node
                       properties → ResolvedLayout.window_frames + window_spec(), WindowState / WindowGeometry per kind,
                       WindowStateFile = `window-state.json` v1, PopOut / PopOutChange / PopOutOpen / PopOutReport, issues);
                       GetWindowStates / SetWindowState / ResetWindowStates → WindowStates, WindowStateChanged; ListPopOuts /
                       PopOutWindow / ReturnPopOut / ClosePopOut / FocusPopOut → PopOuts, PopOutChanged; DesktopHost
                       open_pop_out / close_pop_out / focus_pop_out, DesktopChange::PopOut (no longer Copy);
                       M5c review (ADR 0122): pop_out is opt-in (DEFAULT_WINDOW_SPEC.pop_out = false, layout.kdl
                       `pop-out=#true`), PopOutWindow / PopOutOpen size + min_size (pop_out_sizes)
                       M5d (ADR 0131): editing.rs (LayoutPlacement into / beside + DockSide, NewWidget, ToolbarSlot bar /
                       more, ThemeEditTarget user / theme, ThemePatch set-token / set-part-property / reset-part,
                       ThemeDetails + ValueOrigin, HistoryScope layout / appearance, EditKind, EditIssue, EditEntry /
                       EditHistory, config_revision = FNV-1a 64); LayoutPatch move-pane / swap-panes / add-widget /
                       remove-node / set-hidden / apply-preset / reset-window / move- / add- / remove-toolbar-item;
                       M5d integration (ADR 0137): EditIssue::NotReady removed; menus.rs context part `nav-rail` (View menu)
                       (+ kind / kind_of); LayoutNode.hidden (is_hidden, at_path), LayoutPreset + PresetNode =
                       ResolvedLayout.presets; UpdateLayout.base_revision; GetEditHistory / UndoEdit / RedoEdit →
                       EditHistory, EditHistoryChanged; GetThemeDetails, EditTheme, DuplicateTheme / RenameTheme →
                       ThemeSaved, DeleteTheme
                       P3 (ADR 0164): mail_actions.rs (MessageTarget message / conversation = ConversationRef thread +
                       listed folder, MailAction, ConversationReach listed / whole / newest = MailAction::reach,
                       MailActionKind / MailActionIssue, MailActionResult + MailBatchId undo); ApplyMailAction /
                       ResolveMailTargets / UndoMailAction; MCP `conversations` args; remote_content FRAME_HEIGHT_MESSAGE /
                       RENDER_PARENT_PARAM / MAX_FRAME_HEIGHT; R5 (ADR 0235): MessageTarget list = ListTarget / MailList,
                       MAX_REQUEST_BYTES
                       Q2 (ADRs 0172, 0175): testing.rs (feature `testing`: sample contract values, test instants such as
                       TUESDAY_NOON), request_groups (macros), Request / Response::wire_type, hosts.rs (is_loopback_host,
                       authority_host, url_host, DNS-name checks), ActionItem (shared by toolbar / menu items),
                       PluginTextField, labels::Labeled (generic over `labeled_enum!`), ts_vectors.rs (Rust answers for
                       the UI's ports, crates/nail-api/fixtures/ts-vectors)
                       Q2 (ADR 0171): ts_constants.rs (ui_constants / plugin_constants → generated `constants.ts`, values
                       re-exported by index.ts; add a contract constant there, then `npm run gen:api`)
                       P2 (ADR 0148): domain ThreadParticipant ({name, email, me, unread}, address flattened) in
                       ThreadSummary.participants, ThreadSummary.latest_from / latest_message, ConversationMessage
                       (MessageSummary flattened + from_me); GetConversation {thread_id, folder_id?} → Conversation
                       ADR 0190: connlog.rs (WireProtocol / WireDirection / WireLevel, ConnectionLogScope account /
                       pim-source / setup, ConnectionLogEntry::line = the one line format, ConnectionLog, settings,
                       ErrorStep, ErrorDetails, SyncErrorRecord, SkippedMessage, AppLog, REDACTED, limits); requests
                       Get / Clear / ExportConnectionLog, Get / SetConnectionLogSettings, ListSyncErrors, GetAppLog;
                       events ConnectionLogChanged (no content), SyncErrorsChanged; `details` on SyncFailed,
                       SendStatus and AccountStatus
crates/nail-connlog    ADR 0190: the one redactor of the workspace (redact.rs: secrets, registered secrets, masked
                       addresses, subjects / display names, user paths — the diagnostics bundle uses it too), protocol
                       rules (imap.rs, lines.rs SMTP / POP3 / ManageSieve, http.rs URLs / request / response lines /
                       error summaries, tls.rs certificate summary); WireTap / ConnTap / HttpTap (protocol clients log
                       only through these: text and literal *sizes*, never bytes), ConnectionLogs (rings per scope,
                       disk mirror, throttled change notices), RotatingFile (also app.log); proptest "no secret
                       survives"
crates/nail-config     theme.kdl / layout.kdl / accounts.kdl parsing, defaults, schema, watcher,
                       format-preserving accounts.kdl writer (AccountsDocument); widget kinds per
                       feature in src/widgets/; rules.kdl in src/rules.rs (WP22);
                       M2c: `sieve` node of an IMAP account, reset-toolbar / reset-key-binding
                       write-back, src/l10n.rs (fluent-bundle `Catalog` over every catalog, English
                       fallback; every ConfigError / rule issue carries a LocalizedMessage) (ADRs 0043, 0046);
                       M2d: `plugin-panel "<plugin>.<panel>"` + `plugin-manager` widgets (widgets/plugins.rs;
                       the pre-M2d `plugin.<id>.<name>` kind is refused), src/plugins.rs placement writer
                       (`placement_layout`, format preserving; toolbars, keys, panels — R10: menu placements
                       are not written, the UI fills `slot "plugins"` from `ListPlugins` manifests) +
                       `InstalledPlugins` for merge conflicts
                       (`preview_merge_with`, `ConfigManager::set_installed_plugins / preview_placements`)
                       (ADRs 0050, 0055);
                       M3a: accounts.kdl `calendar-subscription` / `caldav` / `carddav` nodes (read, write,
                       schema; upsert/remove_pim_source), widgets/pim.rs (typed options of the PIM widgets
                       incl. `calendar-list`) (ADRs 0058, 0062);
                       M3b: account `gmail` node (oauth2 only, no smtp, plaintext only on loopback),
                       widgets/{scheduling,gmail}.rs (WP84 slots) (ADR 0065);
                       M3c: account `exchange` node (engine, host / url, polling, streaming, server-rules;
                       `auth "windows"` only there), widgets/exchange.rs (WP94 slot) (ADR 0072);
                       M4a: widgets/agents.rs (confirmation-center show-history, confirmation-indicator
                       hide-when-empty; ADRs 0079, 0084); M4b: widgets/system.rs (update-settings
                       show-installation, desktop-settings show-dev-endpoint, default-apps show-mapi;
                       ADRs 0087, 0092); M4c: identity `send-as=` / `sender=`, widgets/portability.rs + security
                       future widgets security-recovery-key / security-smartcards (ADR 0094);
                       M5a: themes.rs (embedded defaults/themes/*.kdl + `ThemeCatalog` over <config>/themes/*.kdl,
                       extends chains, ThemeProblem), appearance_edit.rs (comment-preserving writes of the
                       `appearance` node / override tokens), ConfigManager appearance / set_theme /
                       set_theme_preferences / set_system_appearance / reload_themes, ConfigUpdate::ThemeChanged
                       (before Changed), css::MODES + `compact`; tests/integration/theme_contrast.rs (WCAG per theme, the
                       pair table every default part rule must stay within), tests/integration/appearance.rs (ADRs 0102–0104);
                       M5b (ADR 0109): layout.rs `views` / `rail` / `settings-page` sections (replace the base as a
                       whole; checks: view window exists without a view-host, default / rail views exist, shell widgets
                       need their section), toolbar `hide-disabled=` / `overflow=`, item `rank=` / `display=`, `more {}`,
                       menu `header`; widgets/shell.rs (nav-rail, view-host, settings-page, list-header),
                       OptionType::Words (folder-tree sections / favorites, list-header chips); ui_state.rs
                       (ConfigManager::ui_state / set_ui_state, atomic `ui-state.json`); ConfigManager::appearance_for
                       (appearance + theme for another OS state, per remote session); render / write-back keep the M5b
                       toolbar properties
                       M5c (ADR 0116): `window` node properties size= / min-size= / modal= / resizable= / pop-out= /
                       instances= (LayoutFile.window_frames, merged field by field; render / merge / write-back keep them);
                       window_state.rs (ConfigManager::window_states / set_window_state / update_window_state /
                       reset_window_states, atomic `window-state.json`); tests/integration/m5c_windows.rs
                       M5d (ADR 0131): `hidden=` on every layout node, `presets` section (preset / split / stack / tabs /
                       pane; replaces the base as a whole; panes a breakpoint lacks are no error), widgets/editors.rs
                       (layout-editor-settings, toolbar-editor-settings, theme-editor); edit_history.rs (undo history
                       per HistoryScope recorded by every theme / layout write, undo / redo with conflict check + force,
                       update_layout_checked base revision); slots of WP184: layout_edit.rs (the M5d patches, routed
                       from write_back.rs) and theme_edit.rs (theme_details / edit_theme / duplicate / rename /
                       delete_theme); tests/integration/m5d_contract.rs
                       M5d (ADR 0136 WP184): layout_edit.rs (move / swap / dock / add / remove / hide, presets, reset-window,
                       toolbar bar<->More; marker properties `__nail_edit_*` never reach the file), theme_edit.rs (EditTheme
                       tokens / modes / parts, Duplicate / Rename (selection and extending themes follow) / Delete (fallback
                       by kind), GetThemeDetails origins, id_from_name = NFKD without marks like the UI's themeIdFromName),
                       kdl_edit detach / put / reindent / replace_with / set_arg; golden files
                       tests/golden/{layout_edit,theme_edit} (NAIL_UPDATE_GOLDEN=1)
                       R10 (ADR 0264): menu `slot` / `hide` and `menu "<name>" extends="default" { hide; move }`
                       (layout.rs, LayoutFile::menu_changes), menu_changes.rs (apply on merge; the menu editor's
                       CustomizeMenu / ResetMenu write-back), render::menu_changes; tests/integration/r10_menus.rs
crates/nail-store      SQLite metadata (v19), blob store, per-account operation queue with sync-side
                       merge, threading (JWZ), drafts/outbox + attachments, search filters (ADR 0015);
                       v4: collected addresses, rule runs (undo), MCP clients/grants/audit, saved searches;
                       v5: keyring, trust decisions, Autocrypt peers, vault state, message security,
                       app settings (src/crypto.rs, ADR 0029); seal.rs: DataCipher, nail_seal /
                       nail_open SQL functions, SEALED_COLUMNS, convert_fields, compact; BlobStore
                       set_cipher / convert / hashes / remove_temp_files (ADR 0032);
                       v6: remote.rs — remote users (Argon2id hash / keychain TOTP ref only),
                       passkeys, devices, sessions (token hashes, rotation), pairing codes,
                       throttle, remote audit, remote-content allow-lists (ADR 0036);
                       v7: triage.rs — messages.body_state, snoozes, junk classifier (hashed
                       tokens; untrain_junk), notification overrides, Sieve state + vacation
                       (clear_sieve_upload) (ADR 0043); bodies.rs (headers-only merge, attach /
                       detach bodies, fetch targets), lock.rs DataDirLock (ADR 0046);
                       v8: sieve_state.location / server_rules (SieveUpload), folder_marks
                       (the hidden Snoozed folder), wake_snoozed (records + queue in one
                       transaction), orphaned_in_folder, bounded junk training (ADR 0049);
                       v9: plugins.rs — installed plug-ins, grants, settings, per-plug-in KV storage
                       with quotas (QuotaExceeded), bounded logs; storage values + log messages
                       sealed at rest (ADR 0050);
                       v10: PIM — sources (local row), collections, raw objects (sealed), events /
                       tasks / contacts (data sealed), groups, links, instance cache, reminders,
                       pim_ops queue (ADR 0058); src/pim/ (WP73): collections, items (user writes + PIM
                       queue in one transaction, server merge with conflict copies), ops (replay), instances
                       (InstanceExpander, 90-day chunks, note_zone_data), contacts (duplicates, merge links,
                       Collected book, suggest_recipients), reminders, time (ADR 0061);
                       v11 (ADR 0065): messages.remote_id (MessageSource.remote_id), scheduling.rs (itip_state
                       moves forward only, received / sent iTIP messages, settings), gmail.rs (history id,
                       labels ↔ tags / folders, per-message labels + category, label op queue); summaries
                       carry `gmail` (attach_tags), MessageFilter::GmailCategory (ADR 0070);
                       src/pim/freebusy.rs (WP83 slot);
                       v12 (ADR 0072): pim_sources rebuilt (kind exchange + account_id; schema.rs
                       Migration::rebuild runs a step with foreign keys off + foreign_key_check), exchange.rs
                       (cursors per folder / mailbox / PIM collection, remote ids + change keys, mailboxes,
                       categories, automatic replies + exchange_ops payload sealed, rules, rooms, the Exchange
                       operation queue); Calendar / AddressBook `.exchange` read from exchange_pim_collections;
                       v13 (ADR 0078): exchange_sync.rs (full listings kept across passes: exchange_listed +
                       exchange_pim_collections.full_sync_page; exchange_removed = removals kept until the mailbox
                       was synced (moves by other clients); exchange_meeting_answers, comment sealed);
                       v14 (ADR 0079): agents.rs (confirmations: view + payload sealed, decided once, idempotency
                       key per actor, history 500; action_policies, `allow` refused for destructive kinds),
                       mcp.rs rate limits + mcp_idempotency (sealed), plugin_activity.rs (jobs, hook stats, CPU
                       per minute)
                       v15 (ADR 0094): crypto_keys rebuilt for `smartcard` keys (secret_ref = SmartcardKeyRef JSON);
                       messages.remote_thread_id (MessageMeta.remote_thread_id, set_message_remote_thread_id:
                       `remote-thread:<account>:<id>` in thread_refs);
                       M4c WP122 (ADR 0095): dbfile.rs full-file encryption (SQLite3 Multiple Ciphers via the root
                       `[patch.crates-io]` libsqlite3-sys = crates/nail-store/libsqlite3-sys-sqlite3mc, a stand-in with
                       the original crate's API over `sqlite3mc-src`), Store::open_with_key / rewrite_file (VACUUM INTO
                       + rename, crash safe) / file_encryption; thread/mod.rs subject fallback uses the partial index
                       (SUBJECT_REPLY_SQL / SUBJECT_ORIGINAL_SQL, EXPLAIN test; WP123 found the quadratic scan);
                       post-M4c (ADR 0101): BlobStore removal_mark / removed_since, sync lookups (message_id_by_uid,
                       message_exists, uidless_message_by_message_id with an EXPLAIN test, folder_uid_flags), one cached
                       upsert per message (row + subject key + meta);
                       P2 WP201 (ADR 0149): thread/conversation.rs (ConversationFolders threaded / singles / sent +
                       retain, OwnAddresses, list_conversations / conversation / summarize_conversation, single-<id> rows
                       for Drafts); v16 covering index messages_folder_thread(folder_id, thread_id, date_sort);
                       v17 (P3, ADR 0164): thread_activity (per folder + thread order key incl. the Sent join;
                       thread/activity.rs PAGE_SQL / COUNT_SQL; WP-perf maintains it from v18), mail_batches /
                       mail_batch_ops (mail actions with inverses for undo; mail_batches.rs)
                       v19 (ADRs 0190 / 0191): sync_errors.rs (sync_errors: last error per account / folder,
                       sync_skipped: messages a folder sync skipped, with attempts and ErrorDetails)
                       v23 (ADR 0233): sync_refetch (server UIDs to fetch again: held back by a waiting or
                       failed move-out, or given back by a dismissed write: `dismissed`, v37; remote_refetch, v37,
                       is the same for API accounts, by remote id); drafts linked to a received message
                       unlinked (compose.rs unlink_received_server_copies)
                       v18 (P3 WP-perf, ADR 0166): five triggers keep thread_activity equal to the backfill
                       (activity.rs MAINTENANCE_SQL; a later migration that rebuilds messages / folders must recreate
                       them); ListThreads pages are index ranges on the table, one batched read per page
                       (listed_page_sql), narrowed remote Sent grants fall back to GROUPING_PAGE_SQL; activity_tests.rs
                       random-write consistency; P3 WP-actions-core (ADR 0165): thread/targets.rs conversation_targets
                       (every stored copy per reach), mail_batches.rs apply_mail_batch / undo_mail_batch (one
                       transaction, purged after 1 h / beyond 50, actor-owned), queue.rs group keys (replay hands
                       consecutive same-key operations to an engine at once; tests/integration/queue_groups.rs);
                       R5 (ADR 0236): apply_mail_batch_part (a later part joins the batch through `into`),
                       undo_mail_batch_part / undo_mail_batch_rest, message_mark + target_messages
                       (thread/targets.rs), STATEMENT_CACHE (64, store.rs); v24 (ADR 0238,
                       thread/targets.rs V24): messages.listed_seq + counter message_listed_seq, set by triggers
                       on insert and folder change (TargetMessage::listed_seq, the `as_of` mark);
                       stored_target_messages / message_threads skip gone messages; MailBatchApplied::gone
crates/nail-mime       MIME parsing, HTML sanitizing, top-level header list (rules); message_file.rs
                       (read_message_file, localized MessageFileError, MAX_MESSAGE_FILE; ADR 0054); domain.rs,
                       auth_results.rs (RFC 8601, trusted authserv-id), links.rs (link / attachment
                       warnings) (ADR 0032); remote_content.rs: ProxyRewriter, parse_message_with
                       (remote references counted, rewritten to nail-proxy: URLs; ADR 0041);
                       markdown.rs: text/markdown alternatives as bodies (comrak; ADR 0046);
                       P1 (ADR 0140): sanitize_mail_html for mail bodies (keeps class / id and `<style>` blocks;
                       sanitize_html unchanged for plug-ins / quoting), document.rs (html5ever tokenizer: style blocks,
                       body attributes → `body` rules), css.rs (style-sheet filter: only @media / @supports / @font-face, remote url()
                       counted / proxied, no position fixed / content text; @font-face (ADR 0276): fixed
                       descriptors, src = url() + format / tech only, remote sources counted as web fonts
                       (`SanitizedHtml::remote_fonts` → `RemoteContentInfo::fonts`), no local()), cid: images → capped data: URLs (2 / 8 MiB)
                       only in ParsedMessage / MessageBody.reader_html (sanitized_html keeps cid: for quotes, MCP,
                       plug-ins; sanitize_mail_html_portable); no `{` / `}` in kept declarations (ADR 0145)
crates/nail-proto-imap IMAP client (IDLE/watcher, CONDSTORE/QRESYNC, writes, OAuth2, COMPRESS; ADR 0018);
                       bodies.rs (BodyFetch, fetch_batch_with, fetch_body), search.rs (SearchKey,
                       search_messages) (ADR 0046); ADR 0191: no ENVELOPE, salvage.rs (lenient FETCH reader),
                       resilient.rs fetch_batch_resilient (split refused batches, FetchFailure per message),
                       (CONDSTORE) / (QRESYNC) refusals fall back, oversized literals dropped in step;
                       ImapConfig.tap, last_command / last_response (ADR 0190)
crates/nail-proto-smtp SMTP submission (lettre) → OutgoingTransport (ADR 0017); SmtpConfig.tap (ADR 0190)
crates/nail-proto-pop3 POP3 client (in-house) + leave-on-server policies (ADR 0017); Pop3Config.tap (ADR 0190)
crates/nail-auth       OAuth2 (PKCE, loopback), token manager, keychain SecretStore (ADR 0017); OAuthTaps:
                       token requests log into the account's connection log, flows into setup's (ADR 0190)
crates/nail-discovery  autoconfig / ISPDB / SRV / Autodiscover (ADR 0017); system_dns.rs SystemDns
                       (DnsQuery_W on Windows, no DNS sockets; mock DNS bound to loopback; ADR 0057);
                       M3b: Gmail API candidate first (DiscoverySource::Provider) for gmail.com / googlemail.com /
                       Google MX (ADR 0070)
crates/nail-search     Tantivy index + query language parser (ADR 0016); open_with(DirectoryWrapper)
                       for the sealed index, IndexPolicy (decrypted indexing opt-in) (ADR 0032);
                       imap.rs: query → IMAP SEARCH key (needs_server, server_search) (ADR 0046);
                       pim.rs: PimIndex (events, tasks, contacts, groups; the core keeps it in memory)
                       (ADRs 0061, 0063)
crates/nail-testkit    mock IMAP server (SEARCH incl. TEXT / BODY / OR / NOT), .eml corpus, demo seed;
                       font.rs: a tiny TrueType font made in code (web-font tests, ADR 0276);
                       corpus/crypto/{pgp,smime}: end-to-end
                       test vectors (not demo mail; `crypto_fixture`; each has generate.sh + README;
                       smime/ada-{work,home}.p12 are the demo-multi certificates);
                       bin nail-fake-installer (M4b: the updater smoke's "package"; records its command line
                       to NAIL_FAKE_INSTALLER_RECORD instead of installing; ADR 0092);
                       conversations/ = P2 demo conversations (ADR 0152: demo_corpus_with_conversations,
                       conversation_corpus, MailStore::demo_with_conversations, DEMO_CONVERSATIONS; shown by the seeds of
                       nail serve through nail_core::demo::DemoMail; demo_corpus() / MailStore::demo() unchanged);
                       Q2 (ADR 0173): catalog, exchange (shared Exchange fixtures), tokens::FakeTokens, TEST_TIMEOUT (the
                       one test wait); ADR 0191: MessageFault refuse / malformed / withhold / garbage per UID,
                       limit_fetch_uids, refuse_select_parameters (demo-multi controls imap-fault, imap-deny)
crates/nail-testkit-net mock SMTP / POP3 / OAuth2 (add_refresh_token: start signed in) / HTTP / DNS servers (Q2: server.rs
                       shared accept loop, api_mock.rs shared JSON-API mock plumbing; ADR 0173); managesieve.rs:
                       MockSieveServer + validate_script (ADR 0044); dav.rs: MockDavServer (CalDAV / CardDAV,
                       sync tokens, TLS, server-side changes for tests) (ADR 0060); dav/schedule.rs + ical.rs:
                       several principals, schedule inbox / outbox, free/busy POST, switchable
                       auto-scheduling (ADR 0068)
crates/nail-sieve      compiler (rules + vacation → one Sieve script, placement + localized reasons),
                       parse / decompile round-trip harness, ManageSieve client (SieveSession,
                       SieveAuth), upload / remove of the managed script (ADR 0044)
crates/nail-triage     pure logic: tokenizer, junk classifier, snooze scheduler (timer wheel),
                       notification policy + batcher, local times; writes as TriageOp (ADR 0045);
                       reminders.rs: plan_alarms, ReminderScheduler (restart catch-up, snooze / dismiss
                       as ReminderOps), reminder notifications (ADR 0061)
crates/nail-plugins    plug-in host (M2d WP61): PluginHost (one thread + QuickJS runtime per plug-in, CPU
                       budget per call, memory limit, crash isolation), gate.rs permission gate, services.rs
                       PluginServices (implemented by nail-core), prelude.js (`nail.*` API), package.rs
                       (.nailplugin checks, PackageStore keeps approved archives packed and verified by
                       hash), dev.rs (hot reload), l10n.rs (PluginCatalogs) (ADR 0051); M3a:
                       `nail.calendar.events` behind `calendar.read` (ADR 0063); M4a (WP102, ADR 0081):
                       writes.rs (PluginWrite = the MCP tool argument types, through PluginServices::write),
                       hooks.rs (arrival / beforeSend / open with budgets, banner buttons), extensions.rs
                       (composer edits, previews, attachment and link actions, Markdown blocks, MCP tools),
                       jobs.rs (cron on the core's clock, events, CPU quota), nail.l10n, binary fetch bodies
                       ($nailBytes markers via hostPutBytes / hostTakeBytes), panel actions checked against
                       the rendered tree; post-M4c (ADR 0101): reloads serialized, watchers in their own map,
                       PluginHost::subscribe_reloads (PluginReload notices; tests wait on them)
crates/nail-ical       iCalendar / vCard (own lossless content-line layer + patching writers; calcard
                       only for the Windows zone table and VTIMEZONE generation), own recurrence engine
                       (recur.rs, expand.rs instances, edit.rs scopes), tz.rs (IANA/Windows/custom VTIMEZONE
                       matching), alarm.rs, feed.rs (webcal), import.rs previews, issues.rs (ical-*/vcard-*
                       in core-ical.ftl); tests/corpus (synthesized Google/Outlook/Apple/Thunderbird exports,
                       nested .gitattributes -text: edit byte-preserving) (ADR 0059)
crates/nail-event-text Quick create from text (R7, ADR 0246): parse(text, Context { now, tz, locale }) reads a
                       sentence as nail_api::pim::ParsedEventText (title, start / end, place, repetition,
                       UTF-16 spans); keywords.rs (per-language tables, English first), scan.rs (words and
                       the grammar: dates, times / ranges, lengths, all day, repetitions), lib.rs (place,
                       title, start / end rules); src/tests.rs table-driven; the core's ParseEventText calls it
crates/nail-dav        CalDAV / CardDAV client (M3a WP72): DavClient (Basic over TLS / OAuth2 bearer with one
                       refresh, https-or-loopback URL policy, own redirect handling), discovery (configured
                       URL, _caldavs/_carddavs SRV via DnsLookup, /.well-known/, principal + home sets, Google
                       endpoints), PROPFIND / REPORT (calendar-query + time-range, multiget, addressbook-query,
                       sync-collection), sync_collection (RFC 6578 with paging and token reset, ctag/ETag
                       fallback), write_object / delete_object (If-Match / If-None-Match, 412 → server wins),
                       MKCALENDAR / MKCOL / PROPPATCH; DavError → ErrorCode + dav-* texts (ADR 0060);
                       M3b (WP83, ADR 0068): scheduling.rs (discover_scheduling, outbox free/busy POST,
                       CalDavFreeBusy, schedule inbox, SCHEDULE-AGENT / SCHEDULE-STATUS), freebusy.rs
                       (VFREEBUSY build / parse, own_busy_periods), icalendar.rs (content lines, patch_lines)
crates/nail-itip       iTIP / iMIP (WP81, ADR 0066): object (METHOD wins, per-component reading), address,
                       order (SEQUENCE/DTSTAMP), card (role, spoofing, state, actions), apply, build
                       (REPLY/COUNTER/REFRESH/CANCEL/REQUEST/DECLINECOUNTER/delegation), imip (find_itip,
                       OutgoingImip), texts (itip.ftl via Localizer), conflicts, server (RFC 6638
                       SCHEDULE-AGENT); tests/fixtures = synthesized Google/Outlook/Apple/Thunderbird .eml
crates/nail-proto-gmail Gmail API engine (WP82, ADR 0067): client.rs (GmailClient, OAuth bearer with one refresh,
                       RetryPolicy backoff / Retry-After), messages / batch / history / labels / threads /
                       mapping, engine.rs GmailEngine (MailApiEngine + OutgoingTransport, for_account), poll.rs
                       PollTimer, labels::LABEL_PALETTE; feature `testing` = MockGmailServer (in-memory Gmail,
                       injected errors, quota, request log) + fixtures/ (DEMO_MAILBOX, recorded responses)
crates/nail-proto-graph Microsoft Graph engine (WP91, ADR 0073): client.rs (GraphClient: OAuth bearer with one forced
                       refresh, 429 / 503 / 504 with Retry-After, long waits → RateLimited, no repeat of sends / creates
                       after a 5xx, paging / delta links checked against the API origin), batch.rs ($batch, 20 per call),
                       mail / settings / directory / pim modules, engine.rs GraphEngine (ExchangeEngine, for_account;
                       extra: copy_message, attachments, folders, find_meeting_times, …), poll.rs (PollTimer, FolderPoll);
                       feature `testing` = MockGraphServer (in-memory tenant, delta tokens + expiry, $batch, injected
                       errors, request budget, request log) + fixtures (DEMO_TENANT, recorded errors)
crates/nail-proto-ews  EWS engine (WP92, ADR 0074): soap.rs (Exchange2016, falls back to Exchange2013_SP1; faults incl.
                       ErrorServerBusy with back-off), client.rs (EwsClient, lanes = one HTTP/1.1 connection each, Basic /
                       OAuth2 bearer / injected NegotiateAuth bound to the connection, RetryPolicy), mail.rs
                       (SyncFolderHierarchy / SyncFolderItems, MimeContent, Create/Update/Move/Copy/DeleteItem), notify.rs
                       (streaming subscriptions, StreamingWatcher), calendar / recurrence / tasks / contacts.rs
                       (nail_api::exchange::pim shapes), settings.rs (OOF, inbox rules, CategoryList), directory.rs (rooms,
                       GetUserAvailability, ResolveNames, GetDelegate), engine.rs EwsEngine (ExchangeEngine, for_account);
                       feature `testing` = MockEwsServer (in-memory organization, scripted Negotiate, faults, streams,
                       recorded answers in testing::fixtures)
crates/nail-exchange   Exchange common layer (WP93, ADR 0075): autodiscover/ (v2 + POX + HTTP method + SRV, ConfirmRedirect /
                       NeedsLogin, engine choice), http.rs (ExchangeHttp, ReqwestHttp::route_all_to), negotiate.rs (401
                       handshake, Basic over TLS), sspi.rs (SspiNegotiate: NegotiateAuth over SSPI; real in-process
                       handshake tests; ignored live test tests/integration/sspi_live.rs with NAIL_EWS_LIVE_URL), mapping/ (categories,
                       focus, rules, oof, events, tasks, contacts, rooms, text, time, windows_zones = IANA → Windows ids
                       for EWS writes; ADR 0078), texts.rs (exchange-autodiscover-*,
                       -signin-*, -rule-reason-*, -oof-note-*, -pim-reason-*); feature `testing` = MockAutodiscoverServer
                       (multi-host, Basic / scripted Negotiate, request log); engine_glue.rs hidden_folder (the
                       hidden Snoozed folder: find or create, ADR 0282); transfer.rs (`ApiMailbox`: either side of a move between API accounts)
crates/nail-compose    composer: MIME (mail-builder), Markdown (comrak), CSS inlining, quoting (ADR 0023)
crates/nail-rules      rules engine: conditions, actions → planned queue ops with inverses, dry runs (ADR 0024)
crates/nail-mcp        MCP server (rmcp): Streamable HTTP on loopback, grants, audit; McpData trait +
                       CoreData adapter, admin requests, `nail mcp` stdio bridge (ADR 0025);
                       messages.rs (localized texts), configured_port (ADR 0046); pim.rs: read-only PIM
                       resources (nail://calendars, …/events, contacts, tasks) and tools (list_events,
                       find_free_time, search_contacts, list_tasks) via McpData::pim / pim_raw (ADR 0063);
                       M4a: admin `UpdateMcpRateLimits` (ADR 0079); WP101 (ADR 0080): writes/ (write tools:
                       plan → policy → confirmation → McpData::write through the op queue; idempotency, audit
                       before / after without mailbox content), broker.rs (ConfirmationBroker + store-backed
                       StoreBroker), limits.rs (per-client rate limits), prompts.rs (four prompts, core-mcp.ftl);
                       McpData::{write, query, confirmations, render}, CoreAccess::{handle_write, confirmations,
                       render}; McpServer::start_with(WriteSettings); WP105 (ADR 0084): writes/actor.rs
                       ActorWrites (plug-in writes through the same plans, PimDelete), McpData /
                       CoreAccess::{plugin_tools, call_plugin_tool} (plug-in tools in tools/list by scope);
                       R9 (ADR 0260): mail_steps.rs (MailStep, merge_mail_results, run_one_by_one): one agent or
                       plug-in mail write = one batch via CoreAccess::handle_mail_write / McpData::write_mail
crates/nail-pgp        OpenPGP (rPGP): keyring (S2K secrets: passphrase or keychain:nail/openpgp/<FPR>),
                       PGP/MIME sign/encrypt/decrypt/verify, inline read, header protection, Autocrypt
                       L1, WKD + keys.openpgp.org via injected HttpClient (ADR 0030); Error::localized()
                       (`pgp-*` in core-crypto.ftl), Error::NotBase64 (ADR 0054), Error::Problem
                       (Nail's own `pgp-problem-*` texts; ADR 0056)
crates/nail-smime      S/MIME (RustCrypto cms/x509-cert): sign/encrypt/verify/decrypt, chain validation
                       (TrustAnchors), PKCS#12, keyring, Windows cert store + CNG keys (ADR 0031)
crates/nail-vault      encryption at rest: sealed format (XChaCha20-Poly1305), data key in the keychain,
                       SealedDirectory (tantivy), Vault migration plain <-> encrypted (ADR 0032);
                       M4c (ADR 0095): vault.json (vaultfile.rs: keychain ref, key check, data key wrapped by the
                       recovery key), recovery.rs (create / verify / rotate / restore / remove), datadir.rs
                       open_data_dir → Ready {store, blobs, vault} | Locked(LockedVault), Vault::with_full_file_encryption
                       / encrypt_database_file (the database file key is derived from the data key)
crates/nail-remote-auth remote-UI auth: passkeys (webauthn_rp), Argon2id + TOTP, pairing codes,
                       device-bound sessions, rate limits, exhaustive required_access, axum login
                       route / middleware (ADR 0037)
crates/nail-proxy      SSRF-safe remote-content proxy: signed nail-proxy: tokens, private-range
                       blocking, check-then-pin fetcher, size / type limits; `test-support` feature
                       (enabled by nail-core's `demo`) for one loopback port (ADR 0038)
crates/nail-core       Service: routes requests; owns store, search index, accounts.kdl, per-account
                       engines (IMAP IDLE / POP3), op replay, outbox, OAuth2, virtual accounts (ADR 0020);
                       M1b: composer.rs (NewDraft…, server Drafts copy), draft_edit.rs
                       (EditDraftMessage: a Drafts-folder message → its draft, or imported into a new one
                       whose server copy it is; `Store::draft_with_server_copy`), rules.rs + rule_mail.rs
                       (rules.kdl, arrival / on-send / schedule / manual runs, undo), mcp.rs
                       (start_mcp_server, McpRunning), customize.rs (write-back, merge) (ADR 0027);
                       M2a: security.rs (every security request), crypto.rs (keyrings, decrypt/verify
                       on read, sign/encrypt + Autocrypt on send, arrivals, configured authserv-ids +
                       suggestion, message_is_encrypted = the MCP `encrypted` gate), vault.rs
                       (VaultCtl, migration with the swappable SearchSlot) (ADR 0034, fixes ADR 0035);
                       M2b: remote.rs (requests, RemoteState: RemoteAuth, lazy proxy Signer / Proxy,
                       RemoteUiCommand host link), remote_access.rs (handle_remote: authorize, grant
                       narrowing, encrypted gate, render_url), launch.rs (launch requests,
                       ImportMessageFile) (ADRs 0036, 0041);
                       M2c (ADR 0048): sieve.rs (upload task, placements, vacation), junk.rs
                       (classifier on the store, MarkJunk, arrivals, TriageOp → queue; R10: junk_run.rs,
                       RunJunkFilter on demand), snooze.rs
                       (scheduler + wake task, hidden Snoozed folder), notify.rs (policy +
                       batching → NotificationRequested), bodies.rs (on-demand fetch), headers-only
                       sync in sync.rs / ingest.rs, server search in search.rs, replay connection
                       in imap_engine.rs, clock.rs AdjustableClock (ServiceOptions::clock),
                       paths::lock_data_dir, strings.rs over nail_config::l10n;
                       M2d (ADR 0055): plugin_host.rs (PluginsCtl: one PluginHost, PackageStore in
                       <data-dir>/plugins, catalogs; CoreServices = PluginServices over store / search, never
                       decrypted bodies, ordered log writer, crash errors recorded, quiet hours for `system`
                       notifications), plugin_http.rs (SSRF-safe `nail.http.fetch`), plugins.rs (every
                       plug-in request; commands / UI actions answer Done at once);
                       M3a (ADR 0063): pim/ (mod.rs routing + PimCtl, sources.rs (accounts.kdl sources,
                       collections, local defaults, conflicts), engine.rs (ICS / CalDAV / CardDAV engines,
                       PimReplayer), feed_http.rs (SSRF-safe subscription fetch, ADR 0064),
                       events.rs (edit scopes, instances, free time, tasks), contacts.rs,
                       import.rs (imports, event / task from email), reminders.rs (scheduler + task),
                       search.rs (in-memory PimIndex)); launch_args.rs (launch-argument parser, shared with
                       app/src-tauri and `nail serve --launch`); links.rs (`OpenLink`: links clicked in mail, ADR 0206);
                       M3b (ADR 0070): scheduling.rs (cards on GetMessage / GetInvitation, arrival processing
                       in the rule-inbox pipeline, answers / organizer flows, iMIP through the outbox as
                       `AutomaticMail::Itip` prepared mail or server scheduling — never both, free/busy own +
                       CalDAV outbox, schedule inbox per CalDAV pass), gmail.rs (Gmail engine loop: labels,
                       full listing with resume / merge, history deltas, PollTimer; GmailExecutor replay; label
                       queue; sending through the API; TestAccount); pim/engine.rs stores RFC 6638 scheduling
                       info with the DAV discovery (`source_scheduling`);
                       M3c (ADR 0077): exchange/ (mod.rs the 18 requests + ExchangeCtl / ExchangeHooks, setup.rs
                       engines (Graph / EWS, SSPI), TestAccount, Autodiscover in DiscoverAccount, sync.rs the engine
                       task (mail per folder, ExchangeExecutor replay, Exchange queue, Graph polling / EWS streaming),
                       settings.rs (categories, automatic replies, rule placement as inbox rules, vacation mapping),
                       pim.rs (`exchange:<account>` source, ExchangeReplayer: meetings through the meeting APIs),
                       snoozed.rs (the server Snoozed folder record, ADR 0282), ops.rs (the Exchange queue's replay));
                       `focus:` (search filter, rules' message view);
                       M4a (ADRs 0079, 0084): agents.rs (confirmations, policies, plug-in activity; the one
                       StoreBroker `confirmation_broker`; `actor_writes` / `actor_write` = plug-in writes through
                       nail_mcp::ActorWrites; `send_draft_checked` before-send hooks, veto map + OverrideSendVeto,
                       added content into the draft, `X-` headers via add_headers in outbox.rs; annotations / previews
                       / actions / job runs through the host; `forget_actor` on revoke / uninstall;
                       render_plugin_blocks at send time), plugin_host.rs CoreServices M4a methods +
                       `Service::clock_moved` (due jobs), rules.rs plugin_arrivals (hooks after the user's rules),
                       context.rs / outbox.rs / pim/reminders.rs plug-in events;
                       M4b (ADR 0087): desktop.rs (desktop requests: app_settings `desktop.*` + the shell's
                       DesktopHost from ServiceOptions::desktop, `unsupported` without; Service::submit_mapi =
                       Simple MAPI → saved draft + LaunchRequest::ComposeDraft, never sent; desktop_settings())
                       M4c (ADRs 0094, 0099): palette.rs (recent actions), print.rs (PrintCtl jobs, PDF via the host),
                       portability/ (mod.rs requests; jobs.rs PortabilityCtl: jobs on the blocking pool + async finish,
                       progress / finished events; mail.rs ImportTarget = MailImportSink (Local Folders tree, or an
                       account's existing folders + AppendMessage, `folder-merged`) and StoreMailSource; pim.rs PimBuffer
                       → import_pim, StorePimSource; backup.rs CoreBackupSource / CoreRestoreTarget (settings.json,
                       keyring.json with keychain secrets, plug-in packages reinstalled disabled); diagnostics.rs
                       collection + DiagnosticsCache (the bundle = the preview)), logs.rs (TeeWriter ring of recent log
                       lines; the binaries tee tracing through it), smartcard.rs (SmartcardCtl = the keyrings'
                       KeyResolver, CorePinSource over PinRequested / AnswerPinPrompt / PinPromptClosed, poller →
                       SmartcardsChanged; recovery-key requests), vault.rs (open via nail_vault::open_data_dir, locked
                       mode = in-memory stand-in store, engines off, restart after RestoreVaultKey
                       (`vault-restart-needed`), encrypt_database_file once after start), api_moves.rs (moves between
                       Exchange / Gmail accounts and IMAP/POP3 → API accounts: `move_out`, `file_copy`, `file_stored`),
                       replay/copies.rs (recognises the copy an earlier attempt filed, ADR 0286), demo.rs
                       FileSecretStore (`<data-dir>/demo-keychain.json` for seeded runs, demo-multi too);
                       post-M4c (ADR 0101): pipeline.rs (overlapping fetch → prepare → store, used by sync.rs
                       store_batches; MailChangedThrottle), ingest::prepare (blob writes + MIME parsing on worker
                       threads) / ingest_prepared, Service::subscribe_plugin_reloads;
                       M5a (ADRs 0102, 0104, 0107): appearance.rs (ListThemes / SetTheme / SetThemePreferences /
                       ReportSystemAppearance; Follow Windows: Service::open keeps a SystemAppearanceWatch on
                       ServiceOptions::system_appearance, else the Windows registry watcher; reports apply only
                       without a watch), attachments.rs (GetMessageAttachment / SaveAttachment); demo_options
                       installs a light ManualSystemAppearance, demo-multi control `system-appearance`;
                       M5b (ADR 0109): ui_state.rs (GetUiState / SetUiState, UiStateChanged); per-session Follow Windows
                       (remote sessions: ReportSystemAppearance kept per session in Inner.session_appearance,
                       Service::session_appearance; GetConfig / theme answers / ThemeChanged / ConfigChanged computed
                       per session in remote_access.rs)
                       M5c (ADR 0116): windows.rs (window-state requests, pop-out list Inner.pop_outs, PopOutWindow /
                       Return / Close / Focus through the DesktopHost, DesktopChange::PopOut reports keep the geometry per kind)
                       M5d (ADR 0131): editing.rs (GetEditHistory / UndoEdit / RedoEdit, the theme editor's requests;
                       broadcast_history after every theme / layout write; the watcher sends EditHistoryChanged when the
                       files change on disk)
                       P2 (ADRs 0148, 0149): conversations.rs (own_addresses_by_account = "me" from accounts.kdl addresses +
                       identities + stored accounts; list_conversations / get_conversation with FolderFilter; conversation_row /
                       thread_row rebuild rows from the granted folders for remote sessions); demo.rs DemoMail (Corpus /
                       WithConversations: the seeds of `nail serve` add nail-testkit's demo conversations; seed_demo_with,
                       start_demo_imap_with, start_demo_multi_with);
                       P3 (ADR 0164): mail_actions.rs (ApplyMailAction / ResolveMailTargets / UndoMailAction; conversation
                       targets resolved per reach, within a remote grant); WP-actions-core (ADR 0165): one batch per
                       action sorted by (account, folder), undo per actor (`user`, `remote:<session>`, `mcp:<client>`,
                       `plugin:<id>`), plan_snooze / plan_mark_junk (undo cancels wake timers / training), replay.rs
                       grouped IMAP UID STORE / MOVE per folder, gmail.rs + exchange/sync.rs grouped writes,
                       exchange/batch.rs (RunningEngine.batch = the concrete Graph / EWS engine for write_many);
                       tests/mail_actions.rs; R4 (ADR 0230): ops_summary.rs (GetOpsSummary, coalesced OpsChanged,
                       RetryOp / RetryFailedOps / DismissFailedOps over all four write queues); R5 (ADR 0235): mail_lists.rs (the rows of a list target;
                       ADR 0236: ROWS_PER_STORE_CALL, the `mark-<n>` as_of mark, actions in parts with one undo; ADR 0245:
                       replay_retry.rs, quick retries of deferred replay passes); R9 (ADR 0260):
                       Service::apply_mail_steps (an agent's or plug-in's call as one batch, named after its main
                       action; Event::AgentChangedMail), the local user's UndoMailAction undoes any actor's batch
                       (Store::undo_mail_batch* only_of: None); R9 (ADR 0261): pim/undo.rs (the request's recording,
                       UndoPimChange, the question when mail went out), pim::handle_as / acts_as_actor (agents,
                       plug-ins and remote sessions record and undo as themselves; mcp.rs, remote_access.rs)
crates/nail-mapi       Simple MAPI provider (M4b WP111): cdylib nail_mapi.dll (shipped as mapi\<arch>\NailMapi.dll)
                       + rlib + bin nail-mapi-harness (send / documents / exports / registry; without arguments a
                       fake Nail.exe on NAIL_MAPI_PIPE); windows/exports.rs (13 Simple MAPI exports, signatures
                       checked against windows-sys LPMAPI*), windows/decode.rs + memory.rs (VirtualQuery-checked
                       reads of caller structs), windows/client.rs (named-pipe client, same-user server check,
                       starts Nail.exe — never for an elevated caller; NAIL_MAPI_PIPE / NAIL_MAPI_APP only with
                       the test-only feature `test-overrides`, which the crate's own tests and the e2e build
                       enable), windows/server.rs (reference pipe server), windows/staging_root.rs (RootGuard:
                       staging root not a reparse point, owned by user / Administrators / SYSTEM, pinned),
                       forward.rs, staging.rs (attachment copies in %TEMP%\nail-mapi, sweep of own
                       `<pid>-<hex>-<n>` folders only, limit nail_mapi_protocol::MAX_ATTACHMENT_BYTES),
                       registration.rs (HKLM Clients\Mail\Nail values, .reg rendering) (ADRs 0087, 0088, 0093);
                       depends on nail-mapi-protocol, not nail-api (ADR 0215)
crates/nail-mapi-protocol The Simple MAPI pipe protocol, WindowsArch, the install registry names and
                       MAX_ATTACHMENT_BYTES (ADR 0215); nail-api re-exports it as nail_api::mapi (plus
                       result_for_error), desktop::WindowsArch, desktop::registry, compose::MAX_ATTACHMENT_BYTES
crates/nail-portability M4c WP121 (ADR 0096): importers (mbox streamed: mboxrd / mboxo / mboxcl(2), EML folders,
                       Maildir incl. Dovecot / Courier keywords, Thunderbird profiles: profiles.ini, prefs.js account
                       proposals, Local Folders / POP3 mail, abook.sqlite / history.sqlite / Mork .mab address books,
                       msgFilterRules.dat rule proposals; ics / vcf via nail-ical), exporters (mbox / EML / Maildir / ics /
                       vcf, temp file + rename), `.nailbackup` (backup/: Argon2id + XChaCha20-Poly1305 STREAM over a zip
                       with manifest.json first, random-access reading, restore plan = dry run, restore report),
                       diagnostics.rs (Redactor + bundle writer); the core implements the traits in sink.rs
                       (MailImportSink, PimImportSink, MailExportSource, PimExportSource) and backup/ (BackupSource,
                       RestoreTarget); job.rs JobContext (cancel flag, throttled progress) + finish_report; feature
                       `testing` = KdfParams::insecure_for_tests; fixture tests/fixtures/thunderbird (SQLite books
                       regenerated with NAIL_REGENERATE_FIXTURES=1); post-M4c (ADR 0101): files.rs (`<name>.nail-part`
                       + rename; an existing target is replaced only with `overwrite`)
crates/nail-pkcs11     M4c WP122 (ADR 0095): PKCS#11 smartcards over cryptoki: Module / CryptokiModule, Smartcards /
                       CardKey (PIN flow: retry, last try, locked, cancel; PIN never stored; login cache),
                       BlockingPinSource (adapts the async PinSource; card operations run on blocking threads),
                       feature `testing` = SoftToken (in-memory RSA / P-256 token); nail-pgp / nail-smime smartcard.rs
                       (card keys; Keyring::with_smartcards / use_smartcard_key)
crates/nail-bench      M4c WP123 (ADR 0097): corpus.rs (deterministic 100k corpus), mock.rs (mock IMAP server in a
                       child process), run.rs (metrics through Service; the account is handed over as local so
                       `nail serve` shows the data), memory.rs; bin nail-bench (run / check / corpus / mock-imap);
                       budgets = e2e/perf/budgets.json
crates/nail-util       Q2 (ADRs 0171, 0173): shared helpers without dependencies; time.rs (days_from_civil / civil_from_days,
                       is_leap_year, days_in_month, unix_now (+ _secs / _millis / _nanos, unix_secs_of), iso_date,
                       parse_iso_date, rfc3339_utc (+ _opt / _millis), rfc3339_now (+ _millis), weekday_from_monday,
                       last_weekday_of_month, SECS_PER_DAY: the one civil-date and clock implementation), color.rs (WCAG
                       hex / luminance / contrast), snapshot.rs (write-or-compare of snapshot and golden files), batch (batched writes
                       with a one-by-one fallback), expiring (expiring map), group (grouping in first-seen order), ical_text, markup (HTML escaping), mime_text,
                       named (case-insensitive pair lookups), percent, redact, sieve_lex (the Sieve lexer), file_name
                       (safe file names: safe_name cut at the end for exports, safe_attachment_name keeping the
                       extension for opened attachments and Simple MAPI copies; ADR 0211)
crates/nail-build-info R9 (ADR 0259): the build's git commit and its date for About Nail; emit() for the binaries'
                       build scripts (local git, NAIL_BUILD_COMMIT / NAIL_BUILD_DATE override), build_info!() builds
                       nail_api::about::BuildInfo (ServiceOptions::build) in nail-cli and the desktop app
crates/nail-net        Q2 (ADR 0173): shared plumbing of the protocol clients and mock servers, features http / io /
                       deflate / tls / xml: streams, TLS, line framing, HTTP client / retry / errors, one ApiClient for
                       Gmail and Graph, the poll timer, the XML tree, ports and status codes
crates/nail-server     axum: UI bundle, WebSocket API, blobs, test controls (demo-multi only);
                       M2b: bind_with (TLS rustls + ring, rcgen certs, instant-acme, headers,
                       sandbox origin, proxy route, `auth`), remote_ui.rs RemoteUiHost (ADRs 0038, 0041);
                       lan.rs: LAN address from the interfaces, no socket (ADR 0057);
                       M2c: render tokens bound to the session (sandbox.rs), proxy_limit.rs (ADR 0048);
                       P3 (ADR 0168): sandbox.rs FRAME_SCRIPT (hash-pinned script-src, posts the height to `parent`,
                       which must be a frame-ancestor, else 400; ADR 0206: also the hovered / clicked link, links never
                       navigate the frame)
crates/nail-cli        `nail` binary; messages.rs (localized stderr), headless `nail mcp`
                       (`--config-dir`, `--no-start`, `--mcp-port`; prints waiting confirmations to stderr, M4a),
                       serve holds the data-dir lock (its clock-set / clock-advance controls run due plug-in jobs);
                       plugin.rs: `nail plugin dev <folder> [--url|--data-dir]` over the running serve's
                       WebSocket (`nail serve` writes <data-dir>/ui-endpoint.json) (ADR 0055);
                       `nail serve --launch <file-or-link>` (M3a)
app/src-tauri          Tauri 2 desktop shell (starts the MCP server on the settings' port and
                       restarts it on change, and the remote-UI host; data-dir lock; OS notifications
                       for NotificationRequested; main window created in code; nail-proxy protocol;
                       single instance); launch.rs,
                       portable.rs, setup_helper.rs; windows/ (installer sources: nsis/ template copy +
                       hooks + strings (ADR 0040), wix/nail.wxs MSI fragment + bundle.json (upgrade code)
                       (M4b WP112, ADR 0089); tests/integration/installer.rs checks them);
                       M4b shell (WP113, ADR 0090): registry.rs (Registry trait; WindowsRegistry with
                       NAIL_REGISTRY_ROOT; MemoryRegistry for seeded runs), install.rs (InstallationInfo, HKLM
                       facts before HKCU, UpdateSource from plugins.updater: the manifest URL as configured,
                       <repository>/releases/latest/download/latest.json in a release (ADR 0210: no channels),
                       NAIL_UPDATE_ENDPOINT / NAIL_UPDATE_PUBKEY loopback-only test override); every test variable only with the feature `test-overrides`
                       (shell::test_env; e2e desktop build only, ADR 0093), default_apps.rs,
                       startup.rs (Run key; the MSI's machine-wide entry counts, never duplicated),
                       updater.rs + updater_tauri.rs (update states over tauri-plugin-updater; installs a
                       downloaded update on restart or quit), dev_endpoint.rs (127.0.0.1, bearer token, no
                       Origin), mapi_server.rs (named pipe, first instance, current-user DACL; waits for the
                       client to close before disconnecting), win.rs, host.rs (ShellHost: DesktopHost), tray.rs,
                       shell.rs (tray menu, second start, seeded-only test control `nail_test_shell`);
                       tests/integration/mapi_wired.rs (DLL client → pipe server → core; ADR 0092);
                       M4c (ADR 0099): printing.rs (PDF: hidden window `print-<job>` on `#/print/<job>`, waits for
                       PrintViewReady, WebView2 PrintToPdf via webview2-com), dialog.rs (PickPath: Windows common item
                       dialog on an STA thread, elsewhere `rfd` — NSOpenPanel / GTK 3, ADR 0211); capabilities
                       cover `print-*` windows; ADR 0211: `DesktopHost::open_file` (win.rs `open_file`: ShellExecuteW /
                       `open` / `xdg-open`; test runs record paths for the `opened-files` test control);
                       background.rs (ADR 0146): NAIL_TEST_BACKGROUND_WINDOWS=1 (startDesktop sets it) = every
                       window DWM-cloaked, WS_EX_NOACTIVATE, off the taskbar, never set_focus; no notifications /
                       file dialogs / Settings app; test control `windows` + e2e expectWindowsInBackground;
                       M4b deps: tauri tray-icon, tauri-plugin-updater (rustls / ring) (ADR 0087)
packaging/             M4b WP112 (ADR 0089): updater/dev.pub and release.pub (public halves of the development and
                       release update keys; private keys never in the repo), winget/ facts; README = key handling.
                       Release notes come from userDocs/en/release-notes.md (ADR 0203)
ui/                    React renderer; feature slots in ui/src/features/<name>/ (README there;
                       M2a: security/; M2b: remote/, launch/; M2c: sieve/ (status, vacation),
                       triage/ (junk, snooze, notifications), sync/ (policies, bodies), menus/
                       (context menus, resolve.ts), customization/Editors.tsx; M2d: plugins/;
                       M3a: pim/ (calendar, contacts, tasks; lazyDialogs.ts, parts.ts PIM_BASE_CSS,
                       @internationalized/date + react-aria-components for the date / time picker;
                       ADRs 0058, 0062); M3b: scheduling/ (InvitationCard, AttendeePicker, MeetingPanel,
                       free/busy timeline), gmail/ (label list / editor, category tabs, MessageLabels)
                       (ADR 0069)); M3c: exchange/ (WP94, ADR 0076: mailboxes, categories, Focused tabs, automatic
                       replies, rule badges, room finder, To Do chooser, setup / settings parts; EXCHANGE_BASE_CSS);
                       M4a (ADR 0083): agents/ (confirmation center + dialog, indicator, notices, PolicyEditor,
                       AGENTS_BASE_CSS; model.ts mirrors nail_api::agents, mock.ts), plugins/ extensions
                       (extensions.ts, MessageAnnotations, AttachmentPreview, ActionMenus, ComposerExtensions,
                       SendVeto (sendDraftChecked), Activity; extensionsMock simulates the host, extensionsSeed),
                       mcp/ write scopes + RateLimits; M4b: system/ (widgets update-settings, desktop-settings,
                       default-apps; dialogs about-nail (F1), first-run; FirstRunGate; ProgramDraftNotice in the
                       composer + openProgramDraft for ComposeDraft launches; SYSTEM_BASE_CSS; mock.ts simulates the
                       desktop host: simulateMapiSendMail, setUpdateState, setDefaultApps; ADRs 0087, 0091, 0092;
                       R9: About from GetAbout (about.ts rows / details text / links, widget about-nail for
                       Settings → General → About Nail, action system.whats-new));
                       M4c (ADRs 0094, 0098): portability/ (import / export / backup / restore wizards, diagnostics,
                       jobs + reports, PathField; widgets import-export / backup-restore / diagnostics), palette/
                       (command-palette dialog, palette.open = Ctrl+K, fuzzy.ts, builtinInfo.ts), print/ (print dialog,
                       PrintHost renders `#/print/<job>` with `<html data-nail-mode="print">`, printSheet,
                       PORTABILITY / PALETTE / PRINT_BASE_CSS in theme/compile.ts), security/ (recovery-key widget +
                       dialogs, RecoveryGate, smartcards widget, smartcard-pin dialog; vaultMock.ts);
                       actions/palette.ts (ActionInfo, buildPalette) + Feature.actionInfo;
                       WP105 mounts: composer/pluginExtensions.tsx, reader in
                       widgets/MessageView.tsx (ADR 0084);
                       M5a (ADRs 0102, 0105, 0107): appearance/ (appearance-settings widget, SystemAppearanceReporter,
                       mock.ts mirrors nail_api::appearance and resolves defaults/themes/*.kdl via Vite ?raw),
                       theme/skin.ts (token-only default look of the primitives, between BASE_CSS and the theme's
                       part rules — the base theme has no rules for those parts), widgets/lucideIcons.ts + Icon.tsx
                       (theme icon → Lucide → nothing), widgets/primitives.tsx (Switch, Segmented, Tag, Avatar),
                       widgets/ProblemIndicator.tsx (the compact problem indicator of the search field and the rules
                       window, parts `problem*`, skin `PROBLEM`; ADR 0221), widgets/pickers/ (the shared `Picker` for
                       folders, accounts, tags, addresses, mailing lists and header names, ADRs 0222, 0224:
                       Picker.tsx (props `multiple` = chips, `strict` = only a picked option or empty, `accounts`
                       = the offered accounts; ADR 0228), tree.ts keyboard / tree model, sources.ts, multiple.ts
                       (the pure multi-value rules), PickerField.tsx labelled form picker + `PickerListField`
                       (multi-value), testing.ts (unit-test helpers, not in the barrel),
                       widgets/listSelection.ts (the list-box multi-selection model: `pick`, `gestureOf`, `stepFrom`,
                       `pickAll`, `inListOrder`; rule list and contact list, ADR 0229),
                       searchValues.tsx the search field's values with `useSearchValues`), state/queryText.ts
                       (`searchValueText`, the query language's one quoting rule),
                       widgets/AttachmentCard.tsx + attachmentSave.ts (PickPath → SaveAttachment, else download; name /
                       badge / Open button → OpenAttachment, else download; ADR 0211) + OpenAttachment.tsx (the
                       `mail-open-attachment` confirmation for flagged files; both are `ConfirmDialog`s since R6); widgets/plainTextLinks.ts + LinkedText.tsx (URLs of a
                       plain-text body as anchors → OpenLink);
                       M5b (ADR 0109): features/shell/ (WP161: nav-rail, view-host, view.show / next / previous with
                       the open-the-window fallback; R9: roving tabindex, the rail's own tooltip, rail-hover /
                       rail-pressed / cursor.action in skin.ts, the account button's menu = account radios +
                       layout menu `context:nav-rail.account`), features/settings/ (WP163: settings-page, settings.section),
                       widgets/feature.ts (WP162's registrations, merged like a slot: list-header, list / folder actions),
                       per-package skins shell/settings/pim `skin.ts` after theme/skin.ts; layout/views.ts,
                       layout/overflow.ts (overflowOrder, fitToolbar, shownToolbarItems), layout/settingsIndex.ts
                       (Feature.settings → search index), widgets/folderPane.ts (sections, account colour slots),
                       state/uiState.ts (useUiState / useSetUiState; App.tsx applies UiStateChanged), api/uiStateMock.ts,
                       UiState.activeView / listFilter, ActionInfo.icon (every registered action has an icon),
                       menu headers (`context-menu.header`), appearance applyAppearance (reporter applies its answer);
                       M5b packages: features/shell = NavRail.tsx / ViewHost.tsx / badges.ts / model.ts, skin
                       SHELL_SKIN_CSS (ADR 0110); widgets/ Toolbar.tsx + toolbarModel.ts (measured overflow into More,
                       rank=1 primary), FolderTree.tsx + folderPaneState.ts (grouped pane), ListHeader.tsx + listFilter.ts,
                       proposalToolbars.ts (ADR 0111); features/settings = page widgets, model.ts, store.ts, builtins.ts,
                       formerTabs.json (ADR 0112), draft.ts + confirm.tsx (R6 WD3, ADR 0242); features/pim CalendarList.tsx / PimMenu.tsx / CalendarDialogs.tsx /
                       PimSettings.tsx / colors.ts, skin PIM_SKIN_CSS (ADR 0113); M5b integration (ADR 0114):
                       customization/LayoutMigration.tsx (offers the new default to a pre-rail layout once, UI-state key
                       `customize.layout-offer`, merge dialog prefilled with defaults/layout.kdl via ?raw);
                       i18n/localizer.ts availableLocales (browser languages only against non-empty catalogs);
                       M5c (ADR 0116): state/windows.ts (window ids / specs / checks mirrored from nail_api::windows,
                       resolveWindowSpec = defaults → Feature.windows → layout window_frames, WindowInstanceContext /
                       useWindowInstance, pop-out routes `#/window/<id>`), state/windowState.ts (useWindowStates /
                       useSetWindowState / usePopOuts / usePopOutActions; App.tsx applies WindowStateChanged /
                       PopOutChanged), api/windowStateMock.ts (enableMockPopOuts / simulatePopOutReport), UiState.windows =
                       window ids in z-order + focusWindow, UiState.composers (per instance), Feature.windows; slots
                       features/windows (WP171), features/popout (WP173: PopOutHost rendered by App.tsx on a pop-out route,
                       with its own WindowLayer `main=<window>`; OS close → DOM event POP_OUT_CLOSE_EVENT, ADR 0122);
                       M5c packages / integration (ADRs 0117–0121): layout/WindowLayer.tsx (layer, z-order, modality with
                       owners `modalOwner`, Ctrl+F6, openingOrder), layout/WindowFrame.tsx (frame, title bar + PopOutButton,
                       8 handles, snap preview, keyboard move / size, debounced saves; tabbables / trapTab),
                       layout/windowSpecs.ts (WindowSpecsContext, WindowTitlesContext = Feature.windowTitles),
                       features/windows/{geometry,commands,useViewport,skin}.ts (WINDOWS_SKIN_CSS); features/composer
                       sessions.ts (composer:<key> windows, UiState.composer = focused composer mirror, close guard),
                       ConfirmDialogs.tsx, popOut.ts (preparer / pop-out page / return), windowOf.ts (composerOf,
                       useComposerWindowOf), skin.ts (COMPOSER_SKIN_CSS); features/popout (PopOutButton, PopOutRouter,
                       hooks, model, parts POPOUT_BASE_CSS); widgets/DeletePermanently.tsx; features/plugins/windows.ts
                       (plug-in dialogs `plugin-dialog|modal-<size>:<key>`, `plugin-send-veto`);
                       features/remote/ReauthWindow.tsx (`remote-reauth`); src/m5c.test.tsx (every window);
                       M5d (ADR 0131): state/editHistory.ts (useEditHistory / useEditHistoryStep, App.tsx applies
                       EditHistoryChanged), layout/LayoutChrome.ts (LayoutChromeContext showHidden / renderNode around
                       every rendered node, nodeRefOfPath; the renderer skips `hidden` nodes), api/editHistoryMock.ts
                       (mock histories, simulateExternalEdit); features/layout-editor (WP181, ADR 0133: customize mode =
                       LayoutChrome per window, pane headers / drop targets / palette / presets, keyboard pick-up, store.ts
                       startEditing, SettingsCard `layout-editor-settings`, mock.ts applyLayoutEditPatch, LAYOUT_EDITOR_SKIN_CSS),
                       features/toolbar-editor (WP182, ADR 0134: right-click → `toolbar-customizer:<toolbar>` window (lazily
                       loaded, like the palette), model.ts placement rules, Settings card `toolbar-editor-settings`, mock.ts
                       applyToolbarEditPatch, TOOLBAR_CUSTOMIZER_SKIN_CSS), features/appearance (WP183, ADR 0135: sliders /
                       colour picker / undo on the page, theme editor window `theme-editor` + `theme-new` / `theme-rename` /
                       `theme-delete`, themeEditMock.ts, APPEARANCE_SKIN_CSS); features/palette/infos.ts (paletteInfos /
                       pluginTitles shared with the customizer); the three skins are in theme/compile.ts (ADR 0137);
                       P1 (ADRs 0140–0144): theme/reader.ts (mail's own rules win; "designed" mail keeps its colours on a
                       white page, reading width / smart dark only for plain mail; image placeholders), theme/skinResponsive.ts
                       (RESPONSIVE_SKIN_CSS: container `nail-fields` on window bodies / settings cards, DIALOG_BUTTON_ROWS =
                       sticky last button rows, GROWING_DIALOGS, INLINE_FIELD_ROWS, two panes stack when narrow),
                       features/windows/geometry.ts shownRect(placedOnPage) (windows placed on the page follow it when the app
                       shrinks), layout/engine.ts flexForSize (fixed pane sizes shrink to their min-sizes), features/pim
                       initialScroll.ts, skin constants CALENDAR_CONTAINER / THEME_EDITOR_STACKED / CUSTOMIZER_*,
                       features/system/QueryProblem.tsx (desktop-only cards say so in the browser); test/fastStyles.ts +
                       test/liveEnvs.ts (WP193);
                       P2 (ADR 0148): widgets/messageListSkin.ts (count pill, participants) + widgets/threadViewSkin.ts (the
                       reader's strip / card feed; `thread-view.*` left defaults/theme.kdl), theme/partAliases.ts (renamed
                       parts: old-name rules also style the new part for one release), template filters `names(n)` /
                       `if-many` + field `{participants}`, state/queries.ts useConversation, mailOps findSummary over thread
                       rows' latest_message, api/mockConversations.ts addMockConversation (Inbox + Sent + a draft), slots
                       features/conversation-list (WP202) / features/conversation-reader (WP203);
                       P2 packages: widgets/messageListModel.ts (rows, children, selection by row key, thread fallback,
                       tree moves), MessageListChild.tsx, messageListControl.ts, nextPage.ts (useNextPageNearEnd: the
                       list asks for its next page after every finished fetch, never during one), template filter
                       `then("text")` + field `latest_from`, `data-fields` per row line (Compact hides preview lines),
                       actions list.expand / list.collapse (ADR 0150);
                       widgets/ThreadViewFeed.tsx + ThreadViewModel.ts + ThreadViewScope.tsx
                       (the card feed: per-card scoped UI store renders the reader's per-message widgets, `card=`),
                       features/conversation-reader (conversation.* actions, readerStack.ts + ReaderOffer.tsx = the
                       one-time "Read conversations as cards" offer, UI-state key `conversation-reader.layout-offer`)
                       (ADR 0151); UiState.messageThreads (j / k continue from a conversation's row; ADR 0153);
                       P3 (ADR 0164): features/mail-actions (conversation actions, undo toast), api/mockMailActions.ts (the
                       contract with undo), theme/frameHeight.ts (mail frames report their height through the hash-pinned
                       frame script + postMessage; ADR 0212); P3 packages: actions/mailTargets.ts
                       (currentTargets: context menu → picked rows → selection; conversation + listed folder),
                       features/mail-actions run.ts / store.ts / Toast.tsx / move.ts / skin.ts (MAIL_ACTIONS_SKIN_CSS in
                       theme/compile.ts; one ApplyMailAction per action, undo toast + `mail.undo` = z, card More menus;
                       ADR 0167), widgets/DeletePermanently.tsx asks with the count; widgets/MailFrame.tsx
                       (LocalMailFrame / RemoteMailFrame sized by a geometry rule; FrameHeightGuard in theme/frameHeight.ts,
                       frameHeightOf accepts origin "null" from the opaque sandbox origin; ADR 0168); ADR 0206:
                       widgets/mailLinks.ts (frameLinkOf: links never navigate a mail frame),
                       R4 (ADRs 0230, 0232): state/opsSummary.ts (the status bar's queue tracker: GetOpsSummary /
                       OpsChanged / Resync, OPS_RECHECK_MS re-check), queryKeys.allMessageBodies (Resync refetches
                       the open message), widgets/FolderPicker.tsx (Move window combobox; matchRank, ASKS_BEFORE_MOVE
                       in features/mail-actions/move.ts), R5 (ADR 0237): select all (features/mail-actions/
                       bulk.ts + BulkConfirm.tsx, the list selection's `all` in actions/mailTargets.ts),
                       R6 (ADR 0239): widgets/dialog/ (DialogFooter by role + order.ts footerOrder / viewerOs,
                       dialogOs.ts DialogOsContext, ConfirmDialog, DialogForm, UnsavedPrompt, SettingsSaveBar +
                       settingsDrafts.ts useSettingsDraft, skin.ts DIALOG_SKIN_CSS, QuestionWindow.tsx askQuestion /
                       QuestionWindow and pending.ts pendingSlot / usePendingQuestion, ADR 0244), text/json.ts
                       (sameJson, the one plain-data equality), layout/closeGuard.ts (the window
                       layer's close guard: useCloseGuard, askToLeave, closeWindowNow, prompt window
                       `unsaved-changes:<key>`; installed by features/windows CloseGuardEffect),
                       R7 (ADR 0246): widgets/Popover.tsx (Popover anchored beside / below a rectangle, portalled,
                       placePopover / anchorOf / usePopoverPosition; PimMenu places its menu with it),
                       features/pim/prefs.ts (calendar preferences hooks, working time, ISO weeks, view zones,
                       tasks due, the task drag payload, parseEventText), EventPopover.tsx (the quick look host,
                       PimState.quickLook), mockCalendarView.ts (the mock's R7 answers), gridStyle.ts /
                       lookStyle.ts / viewsStyle.ts (per-package style slots), the time grid's R7 pieces
                       (time.ts placeDay cascade + dragRange / clickRange / visibleInstances, NewEventDraft.tsx
                       the inline title of a drawn event, newEvent.ts defaultEventCalendar / createEventIn, the
                       one "which calendar gets a new event" rule), the views' pieces (viewsModel.ts pure rules,
                       viewHooks.ts zones / widths / drawer mode, QuickAdd.tsx, CalendarSearch.tsx, ZoneChip.tsx,
                       EmptyState.tsx, DueTasks.tsx, CalendarPrefsForm.tsx, viewsTesting.ts test helper),
                       widgets/ReaderLinks.tsx (status overlay, OpenLink, the `mail-open-link` confirmation);
                       RemoteGate.tsx
                       (login gate), api/reauth.ts, theme/trustedHtml.ts (Trusted Types for srcdoc),
                       i18n/format.ts (the only place that formats dates: useDateFormat / formatDateTime;
                       enforced by format.test.tsx; ADR 0054), App.tsx wraps the layout in
                       usePluginLayout (plug-in commands as actions; ADR 0052),
                       theme/BootTheme.tsx (themed boot / login pages), src/a11y.test.tsx (axe in
                       Vitest); vite.config.ts splits vendor / catalogs chunks, TipTap / CodeMirror
                       load lazily
packages/              npm workspaces (M2d, ADR 0053): plugin-api (@nail/plugin-api: src/api.ts = the host's
                       `nail` global (typed by hand, pinned against prelude.js by src/prelude.test.ts), jsx-runtime, globals.d.ts, testing.ts
                       createTestHost (writes, confirmations, hooks, previews, jobs, MCP tools, l10n),
                       src/extensions.ts hook / preview helpers and checks, src/bytes.ts UTF-8 / base64,
                       src/l10n.ts Fluent for the test host, tools/ checkManifest + packPlugin + cron.mjs +
                       catalogs.mjs + bin nail-plugin, scripts/gen-docs.mjs; src/generated from nail-api),
                       create-nail-plugin (template/ plus templates/{hook,composer,attachment}, --template)
                       (M4a: ADR 0082)
examples/              example plug-ins: follow-up (2.0: creates a task), attachment-check (before-send veto),
                       csv-preview (attachment preview) — not workspaces; tests in
                       packages/create-nail-plugin/test/{examples,example,attachment-check,csv-preview}.test.ts;
                       dist/ is gitignored
e2e/                   Playwright tests (support/desktop.ts: WebView2 CDP smoke test; support/mcp.ts;
                       support/plugins.ts + global-setup.ts build the three examples outside the repo
                       (buildExample / examplePackage);
                       tests/plugins.spec.ts (M2d), tests/a11y-windows.spec.ts (axe on every window, tab and
                       dialog in default / high-contrast / dark, self-checked coverage; ADR 0054),
                       tests/pim.spec.ts (M3a; startNail({launch}) passes `--launch`), tests/scheduling.spec.ts +
                       tests/gmail.spec.ts (M3b), tests/agents.spec.ts + tests/extensions.spec.ts (M4a),
                       tests/desktop-m4b.spec.ts (M4b on the desktop app: MAPI harness, tray / start hidden via
                       shellControl, loopback updater with support/updates.ts, MSI facts via NAIL_REGISTRY_ROOT,
                       nail plugin dev, first run; ADR 0092); M4c: tests/m4c.spec.ts (mbox / Maildir / Thunderbird
                       imports, export + re-import byte-identical, backup → new Nail → restore, palette),
                       tests/vault-recovery.spec.ts (startNail({dirs}) restarts on the same directories, the demo
                       keychain file loses the data key), tests/desktop-m4c.spec.ts (Save as PDF); perf/ (M4c WP123, ADR 0097: budgets.json,
                       list.perf.ts with its own playwright.perf.config.ts (not part of `npm run e2e`), run-perf.mjs
                       = Rust run → Playwright → check; reports in <checkout>/.nail-build/perf/<corpus>));
                       tests/m5a.spec.ts (themes, density, Follow Windows via `system-appearance`, user themes,
                       attachment download); tests/m5b-contract.spec.ts (fallback: view shortcuts open the views' windows
                       with a pre-rail layout, palette); tests/m5b.spec.ts (rail / views / badges / remembered view, More,
                       chips, settings search, calendar menu, dates in a German browser, layout offer, remote dark mode);
                       tests/m5c.spec.ts (window manager scenarios) + tests/desktop-m5c.spec.ts (pop-out composer);
                       tests/m5d.spec.ts (in-app editors: layout.kdl / theme.kdl / themes/*.kdl, undo, conflicts);
                       tests/p2-quickwin.spec.ts (P2 quick win: conversation rows + count, the folded strip; screenshots in
                       <build dir>/screens/p2/quickwin/);
                       support/views.ts composerWindow / composerWindows / discardComposer (M5c);
                       support/views.ts (rail, viewRegion, showView, openSettings, readerAction, runFromPalette);
                       Q2 (ADR 0175): servers only via support/nail.ts nailPerTest / nailPerFile / nailFixture /
                       nailOnDemand (support/serve.mjs spawnServe + coreRequest), desktop apps via support/desktop.ts
                       desktopTests / desktopPerFile / desktopPerTest; shared steps in support/{views,compose,mcp,
                       calendar,demo,axe,remote,windowTour}.ts (windowTour = the a11y and P1 window sweeps);
                       support/responsive.ts (P1, ADR 0139: STANDARD_SIZES 1600/1280/1024/800 × 1000/700,
                       expectResponsive / layoutIssues / resizeWindow — overflow, clipping, text running out of a
                       non-clipping box (`overflowing`, ADR 0147), overlap (incl. a text leaf's sideways spill),
                       off-screen, label alignment of [data-part]; screenshots <build dir>/screens/p1/<name>-<w>x<h>.png;
                       self-test tests/responsive-helper.spec.ts);
                       visual/ (M5a, ADR 0106: visual regression, built-in themes ×
                       densities × 9 screens; own Playwright config; baselines in visual/baselines/<platform>
                       (win32 = reference); review page from scripts/visual-review/)
                       readme/ (ADR 0197: the README media, `npm run readme:media` → docs/media/; recorder.ts =
                       frames + drawn pointer, lib/gif.ts = GIF encoding with gifenc)
defaults/              shipped theme.kdl (base + token schema) + layout.kdl (Lucide icon names; M5b: main = nav-rail +
                       view-host, views mail / calendar / contacts / tasks / settings, the mail window, settings window =
                       settings-page, ranked reader bar with More, no main toolbar); themes/ = the built-in
                       themes frost, sage, paper (light), graphite, nocturne (dark), high-contrast (M5a, ADR 0102)
locales/               Fluent catalogs (en, de); core*.ftl = texts built in Rust (M2c; core-plugins.ftl,
                       core-crypto.ftl (pgp-*, message-file-*) M2d); itip.ftl = iMIP mail texts (M3b);
                       M3c: core-exchange.ftl (WP93 + contract ids), core-graph.ftl (WP91), core-ews.ftl
                       (WP92), exchange.ftl (WP94); M4a: core-agents.ftl (contract ids: kinds, states,
                       summaries, fields), core-mcp.ftl (WP101: prompts, tool fields / values, elicitation,
                       audit texts), agents.ftl (WP104), core-plugins.ftl (WP102 host texts, plugin-write-log);
                       M4b: core-desktop.ftl (contract ids: install kinds, update failures / reasons,
                       default apps, mapi-result-*; WP113 shell texts), system.ftl (WP114);
                       M4c: core-portability.ftl (WP121 + contract ids), core-vault.ftl (WP122 + contract ids),
                       portability.ftl / palette.ftl / print.ftl (WP124; palette / print contract ids);
                       M5a: core-appearance.ftl (contract ids: theme names / kinds / sources, densities, issues),
                       appearance.ftl (WP153); M5b: core-shell.ftl (contract ids: views, view actions, toolbar More /
                       group headings, settings groups / default sections, list filters, favorites, folder sections,
                       UI-state issues), shell.ftl (WP161), settings.ftl (WP163); M5c: core-windows.ftl (contract ids: snap
                       halves, instances, window-state / pop-out issues, pop-out changes), windows.ftl (WP171), popout.ftl
                       (WP173); M5d: core-editors.ftl (contract ids: history scopes, edit kinds, edit issues, preset names,
                       config-preset-*), layout-editor.ftl (WP181), toolbar-editor.ftl (WP182), appearance.ftl (WP183
                       theme editor); P2: conversations.ftl (contract: "me", separators, counts / folds, modes),
                       conversation-list.ftl (WP202), conversation-reader.ftl (WP203); P3: core-mail-actions.ftl (contract ids), mail-actions.ftl
                       (WP-actions-ui); Q2: common.ftl (`common-*`, generic labels shared by features); every file is
                       embedded in nail-config l10n.rs
scripts/               build-installer.mjs (NSIS + MSI, --arch / --offline-webview / --update-base, NailMapi.dll),
                       sbom.mjs, installer-smoke.ps1, msi-smoke.ps1, update-manifest.mjs, update-server.mjs
                       (loopback), update-check.mjs, updater-key.mjs, winget-manifest.mjs, release-version.mjs,
                       release.mjs (release:prepare / release:publish; lib/release.mjs, lib/version.mjs: the one
                       version and repository, lib/run.mjs; ADR 0203), import-signing-cert.ps1 / verify-signatures.ps1, lib/ (minisign, sign, winget, …; M4b
                       ADR 0089), check-socket-binds.mjs (ADR 0057), check-private.mjs + lib/private-patterns.mjs
                       (private-data guard, ADR 0192), release-scan.mjs + lib/release-scan.mjs + lib/build-paths.mjs
                       (build-machine paths remapped in release builds, privacy scan of release files, ADR 0284),
                       test/ (node:test);
                       interop/ = separate Cargo workspace (copy the root Cargo.lock in first) (ADR 0040);
                       dev.mjs + tauri.mjs + lib/dev-port.mjs (free dev-server port, Tauri devUrl override);
                       stress.mjs + lib/stress.mjs (a test command in parallel copies, round after round, under
                       CPU / disk load; hung copies killed and counted; R11);
                       Q1 (ADR 0123): check.mjs + lib/check-steps.mjs (`npm run check`), pre-commit.mjs +
                       lib/staged.mjs (.githooks/pre-commit), install-hooks.mjs (`prepare`: core.hooksPath),
                       check-editorconfig.mjs + lib/editorconfig-check.mjs;
                       work-folders.mjs + lib/work-folder.mjs (ADR 0132: create a work folder, clean an idle one, guard the master;
                       assertWorkFolder refuses development commands in a checkout marked as the master, ADR 0199;
                       lib/work-folder.mjs guardMaster also sets the master's core.hooksPath); post-edit.mjs (the Claude Code
                       post-edit hook of .claude/settings.json; small and stable, it loads lib/after-edit.mjs of the edited
                       file's checkout: note cleaning, lib/run-checks.mjs per-file checks shared with pre-commit.mjs);
                       pre-push.mjs + lib/push-plan.mjs (.githooks/pre-push: pushPlan decides per checkout role and
                       remote URL what a push runs or why it is refused; publishPushes for release:publish; ADR 0205)
                       Q2 (ADR 0171): check-duplicates.mjs + lib/duplicates/ (config.mjs thresholds + ignores, jscpd.mjs,
                       sources.mjs lexer, ssot.mjs checks, owners.mjs package of each finding, index.mjs, report.mjs, cli.mjs);
                       duplicates/ = allow.json (reasoned exceptions; `pinnedBy` = the pinning test) + mirrors.json
                       (curated hand mirrors, empty since Q2); the ratchet baselines were deleted at the Q2 integration
                       (ADR 0176: every finding fails); Q2 (ADR 0175): lib/{args,program,cargo}.mjs (argument loop,
                       run-as-main, cargo invocation), test/rust-ts-pins.test.mjs (Rust lists the bindings cannot see)
Quality tooling (Q1, ADR 0123): eslint.config.base.js (shared flat config: typescript-eslint strictTypeChecked +
                       stylisticTypeChecked, type-aware; react() = React / Hooks / jsx-a11y / Nail UI rules),
                       eslint.config.js (all but ui/), ui/eslint.config.js, tsconfig.json (root: types for the loose
                       Node scripts + prelude.js), clippy.toml, [workspace.lints] in Cargo.toml, taplo.toml,
                       .markdownlint-cli2.jsonc, typos.toml, .editorconfig, requirements-dev.txt (typos),
                       .githooks/
```

## Notes by milestone

The contract, integration and review notes of each wave, in short; the ADRs named hold the details.

### M1a

- M1a contract: ADR 0012 (requests, events, engine traits in `nail_api::engine`, expected crate shapes); `accounts.kdl`: ADR 0013 (secrets only as `keychain:` references); libraries: ADR 0014 (TLS = rustls + `ring` only, no aws-lc).
- M1a decisions: ADRs 0015 (store v2), 0016 (search), 0017 (SMTP/POP3/auth/discovery), 0018 (IMAP), 0019 (UI), 0020 (core integration), 0021 (review fixes: UIDVALIDITY-safe replay, Sent copies via the queue, discovery warnings, query limits, `ChooseIdentity`).
- Every M1a request is implemented by the core (ADR 0020); `unsupported` remains for client certificates. The UI `MockTransport` implements the same contract (ADR 0019).

### M1b

- M1b contract: ADR 0022 (requests, store v4, crate stubs, feature slots: `nail-core/src/<pkg>.rs`,
  `nail-config/src/widgets/<pkg>.rs`, `ui/src/features/<pkg>/`, `locales/{en,de}/<pkg>.ftl`). Packages:
  ADRs 0023 (composer), 0024 (rules), 0025 (MCP), 0026 (customization); integration ADR 0027; review
  fixes ADR 0028 (rule mail loop marks, redirects via the outbox, autosave races, MCP grant leaks, undo).
  Every M1b request is implemented by the core and the UI mock.

### M2a

- M2a contract: ADR 0029 (security protocol, identity `crypto` in `accounts.kdl`, store v5, crate
  stubs `nail-pgp` / `nail-smime` / `nail-vault`, slots). Licences: no GPL/LGPL/AGPL; no OpenSSL
  (`cargo tree -i openssl-sys` must stay empty). The crypto crates share rPGP's RustCrypto
  generation (digest 0.10; workspace `sha2-legacy` = sha2 0.10, `sha2` = 0.11 for ids).
  Packages: ADRs 0030 (OpenPGP), 0031 (S/MIME), 0032 (data protection), 0033 (security UI);
  integration ADR 0034. Sending never falls back to plain text (`no_key` / `locked`); decrypted
  content is never persisted (only `message_security` status; search index only with the
  per-account opt-in); MCP needs the `encrypted` scope for it. Seeded runs use
  `nail_core::demo::demo_options` (memory secrets, test CA anchor, offline key lookup);
  demo-multi accounts get keys via `DemoMulti::seed_security`. `Service::search_index()`
  returns an `Arc` (the vault migration swaps the index; never hold it across long work).

### M2b

- M2b contract: ADR 0036 (`nail_api::remote` / `remote_content`, store v6 with hashed or
  `keychain:`-referenced secrets only, crate stubs `nail-remote-auth` / `nail-proxy`, TLS libs in
  `nail-server`, slots incl. WP44's `tauri.conf.json` bundle section, `app/src-tauri/installer/`,
  `.github/workflows/`, `deny.toml`, `scripts/`). Passkeys use `webauthn_rp`, not `webauthn-rs`
  (OpenSSL). `cargo tree -i aws-lc-rs` must stay empty too (TLS = ring). Internet mode is locked
  (`nail_api::remote::internet_mode_lock()`); the core refuses it with `forbidden`. Remote
  sessions carry a `RemoteGrant` (MCP scopes + `admin`), always within device and user.
- M2b integration (ADR 0041): packages ADRs 0037 (auth), 0038 (transport, proxy), 0039 (UI),
  0040 (installer / CI). `nail_server::RemoteUiHost` runs the remote UI from the core's settings
  (off by default; TLS + login); the desktop's own UI (loopback `nail serve`, Tauri) has no login.
  Remote sessions go through `Service::handle_remote` (authorize, grant narrowing, `encrypted`
  gate). The proxy key (`keychain:nail/proxy/signing-key`) is created lazily; seeded runs'
  proxy resolves no names (demo-multi: `images.nail.example` → its mock HTTP server,
  `private.nail.example` → refused). `srcdoc` goes through the `nail-reader` Trusted Types
  policy (`theme/trustedHtml.ts`); the remote UI frames mail from the sandbox origin
  (`MessageBody.render_url`). Launch requests (`mailto:`, `.eml`) go through the core
  (`TakeLaunchRequests`, `ImportMessageFile`; desktop only). E2E remote tests trust the
  self-signed certificate by SPKI (`trustingBrowser`) where WebAuthn needs it.
- M2b review fixes (ADR 0042): `Service::check_remote_request` is an exhaustive match (a new
  `Request` must say what it names); drafts need their identity's account and a readable original
  (`encrypted` gate); remote search filters before paging; remote sockets get
  `Service::remote_event`; outside internet mode only local peers connect
  (`TransportOptions::public_peers`, `nail_api::remote::is_local_address`); the portable zip
  carries `Nail/ui/`.

### M2c

- M2c contract: ADR 0043 (`LocalizedMessage` + `localized` siblings on every diagnostic; Sieve /
  vacation, junk / snooze / notifications, folder sync policies + `headers_only`, context menus,
  `reset-toolbar` / `reset-key-binding`, MCP settings, `RuleFromMessage`; store v7; stub crates
  `nail-sieve` / `nail-triage`; slots incl. `nail-config/src/l10n.rs`,
  `nail-testkit-net/src/managesieve.rs`, `locales/*/core{,-sieve,-triage}.ftl`). The core serves
  the store-backed requests; `SyncSieve`, `PreviewSieveScript`, `MarkJunk`, `(Un)SnoozeMessages`
  answer `unsupported` until WP55. `nail-api/tests/integration/catalog.rs` checks contract Fluent ids.
- M2c integration (ADR 0048; packages ADRs 0044 Sieve, 0045 triage, 0046 engine polish, 0047 UI):
  Sieve uploads run from a core task (digest of the inputs; server rules are skipped on arrival);
  arrivals go security → junk → rules → notifications; snooze = `$Snoozed` + move to the hidden
  `Snoozed` folder (created by the first move) + local wake timers; triage time comes from
  `ServiceOptions::clock`. `--seed demo-multi` adds a mock ManageSieve server (the `sieve` node
  starts switched off: the mock stores but does not run scripts), a Junk folder, a headers-only
  folder `Newsletters`, and test controls `sieve-scripts`, `clock`, `clock-set {at}`,
  `clock-advance {seconds}`.
- M2c review fixes (ADR 0049): the store records where Nail's Sieve script was uploaded and which
  rules it runs (arrival rules skip them across restarts and failed uploads; renamed / moved /
  switched-off / deleted-account scripts are removed from the recorded place); snooze wakes are
  one store transaction (`Store::wake_snoozed`), stranded hidden-folder mail is swept to the
  Inbox; the hidden Snoozed folder is the *marked* one (`folder_marks`; a user's `Snoozed` stays
  visible, Nail's is then `Nail Snoozed`); wake notifications are per account and folder; server
  search hits are `SearchHit.from_server`, capped at a page and not counted in paging
  (`Service::search_with`, `ServerSearchMode`; MCP searches locally); `nail mcp` checks the
  data-dir lock before trusting the endpoint file; `scripts/interop` has ManageSieve tests
  (`sieve` server feature; offline also against the mock).

### M2d

- M2d contract: ADR 0050 (`nail_api::plugins`: manifest, permissions `mail.read`, `mail.read.body`,
  `calendar.read` (placeholder), `ui.dialogs`, `notifications`, `storage`, `network:<host>`; component
  trees; plug-in admin / runtime requests and events; plug-in-facing JSON is camelCase, protocol
  snake_case; store v9; stub crate `nail-plugins` with rquickjs 0.14 + zip 8.6 (deflate via zlib-rs);
  slots `nail-cli/src/plugin.rs`, `nail-config/src/{plugins.rs,widgets/plugins.rs}`,
  `ui/src/features/plugins/`, `locales/*/{plugins,core-plugins}.ftl`, `packages/*`, `examples/`,
  `userDocs/en/plugins/`). Remote sessions use plug-ins only with a grant for every account; plug-in
  administration is `admin`, dev loading desktop only. Host requests answer `unsupported` until WP64.
- M2d integration (ADR 0055; packages ADRs 0051 host, 0052 UI, 0053 SDK, 0054 M2c carry-overs): the
  core owns one PluginHost (created on first use in the runtime; enabled plug-ins start in
  `Service::start`, packages verified by hash); `PluginServices` holds the service weakly and never
  blocks a plug-in thread; plug-in bodies are never decrypted; `nail.http.fetch` runs through
  `plugin_http.rs` (nail-proxy rules); placements go through `nail_config::placement_layout` and the
  merge dialog; `RunPluginCommand` / `PluginUiAction` answer `Done` at once. Core tests of plug-ins
  need `#[tokio::test(flavor = "multi_thread")]` (plug-in threads call back into the runtime).
- M2d review fixes (ADR 0056): plug-in searches are header-only outside `mail.read.body`
  (`PluginServices::mail_search` gets a `body_scope`) and drop encrypted mail while the index holds
  decrypted text; a stopped plug-in is interrupted at once and its API refuses all but logging;
  every log line a plug-in causes counts per call and per minute (`max_log_lines_per_minute`), the
  core's log queue is bounded. `nail-pgp` texts Nail writes itself are `Error::Problem`
  (`pgp-problem-*`); `detail` arguments stay library texts only.

### M3a

- M3a contract: ADR 0058 (`nail_api::pim`: series + overrides, `EditScope` this / this-and-following
  / all, `PimTime` date / floating / zoned, contacts with merge links, tasks, reminders; 52 requests,
  9 events, `NotificationKind::Reminder`; sources in `accounts.kdl` as top-level
  `calendar-subscription` / `caldav` / `carddav` nodes (DAV may name `account=` to share its login;
  built-in `local` source); store v10 (PIM tables, instance cache, `pim_ops` queue, sealed data);
  stub crates `nail-ical` (calcard 0.3, chrono-tz) / `nail-dav`; slots `nail-testkit-net/src/dav.rs`,
  `nail-store/src/pim.rs`, `nail-search/src/pim.rs`, `nail-triage/src/reminders.rs`,
  `nail-config/src/widgets/pim.rs`, `ui/src/features/pim/`, `locales/*/{pim,core-pim,core-ical,core-dav}.ftl`).
  Packages: ADRs 0059 (`nail-ical`), 0060 (`nail-dav`, mock DAV, Radicale), 0061 (PIM store, search,
  reminders), 0062 (PIM UI).
- M3a integration (ADR 0063): `nail-core/src/pim/` serves every PIM request; items are stored as the contract
  type plus the raw text `nail-ical` writes by patching the stored original; writes queue in the PIM queue
  (never for the local source) and wake the source's engine; engines poll ICS (conditional GET) and
  CalDAV / CardDAV (discovery stored on the source row, sync-collection, replay before sync, 412 = server wins
  with a conflict copy) with backoff; reminders run on the triage clock (`ServiceOptions::clock`), notify
  through `NotificationRequested` (quiet hours mute the sound); the PIM search index is in memory; MCP PIM
  resources / tools need `read` and the grant's account per source (`all_accounts` for local / subscriptions);
  remote PIM still needs a grant for every account. Core tests: `tests/pim.rs`, `tests/pim_sync.rs` (mock DAV /
  HTTP servers, `AdjustableClock`). demo-multi adds `work-calendars` / `work-contacts` (mock DAV, password
  `dav-secret`) and the `holidays` feed, controls `dav-objects` / `dav-put` / `dav-delete` / `feeds`.
- M3a review fixes (ADR 0064): untrusted calendar data is bounded — `nail-ical` nests at most 32 levels, recurrence
  jumps ahead (`skip_before`), `MINUTELY` / `SECONDLY` rules stop after 2,000 occurrences, expansions share an
  `expand::ScanBudget` per request (core `Expander::default()`), the instance cache expands outside the store lock;
  subscriptions are fetched only through `nail-core/src/pim/feed_http.rs` (SSRF-safe; plain loopback `http:` only
  with `ServiceOptions::loopback_feeds`, which `demo::demo_options` sets); `DavClient` sends logins only to the
  requested origin (`DavError::RedirectNeedsLogin`); reminders are capped per item (`limit_plan`) and summarized
  when more than three fire at once.

### M3b

- M3b contract: ADR 0065 (`nail_api::scheduling`: iTIP methods, the invitation card on
  `MessageBody.invitation`, `InvitationTarget` message / event, 12 requests incl. free/busy and
  settings; `nail_api::gmail`: `gmail` account node (oauth2, no smtp), messages stored once with
  the folder from their labels, user labels = tags, categories on `MessageSummary.gmail`, 4 label
  requests through a label queue; `MailApiEngine` / `AdaptivePoll` / `FreeBusyProvider`; 3 events;
  store v11 with APIs; stub crates `nail-itip` / `nail-proto-gmail` (mock server: feature
  `testing`); slots `nail-dav/src/scheduling.rs`, `nail-store/src/pim/freebusy.rs`,
  `nail-config/src/widgets/{scheduling,gmail}.rs`, `ui/src/features/{scheduling,gmail}/`,
  `locales/*/{scheduling,gmail,core-scheduling,core-gmail}.ftl`). The core answers every M3b
  request `unsupported` until WP85; a Gmail account's engine reports `unsupported`.
- M3b integration (ADR 0070; packages ADRs 0066 `nail-itip`, 0067 `nail-proto-gmail`, 0068 CalDAV scheduling,
  0069 UI): iTIP mail is recorded and applied on arrival per `SchedulingSettings` (never junk or spoofed);
  answers and organizer mail leave through the outbox as `AutomaticMail::Itip` (prepared MIME as the draft's
  only attachment; undo send) unless the CalDAV server schedules (`calendar-auto-schedule` stored with the DAV
  discovery) — then only the event is written. Gmail accounts run `gmail::run` (no SMTP; `transport()` returns
  the engine; no Sent copy). demo-multi's Gmail account starts `enabled=#false` (the other e2e suites count the
  unified inbox); `scheduling.spec.ts` / `gmail.spec.ts` turn it on or deliver iMIP mail with `imap-deliver`.
  Clippy `large_futures`: boxed futures in `Service::dispatch` (scheduling).
- M3b review fixes (ADR 0071): arrival processing applies nothing whose card has an issue that
  `ItipIssue::blocks_automatic` (sender checks, `organizer-changed`, `sent-on-behalf`, `uninvited-attendee`,
  `not-addressed-to-me`), never `PUBLISH`; remote scheduling requests that mail need `send`; arrival rules /
  iTIP only for Inbox / Other folders (`sync::runs_arrival_rules`, IMAP and Gmail); meetings written to a
  CalDAV source with unknown scheduling get `SCHEDULE-AGENT=CLIENT` (`pim::engine::scheduling_unknown`).

### M3c

- M3c contract: ADR 0072 (`nail_api::exchange`: `exchange` account node with engine Graph (Exchange
  Online, OAuth2) / EWS (on-premises: `auth "windows"` = SSPI Negotiate / Kerberos / NTLM, Basic over TLS,
  OAuth2 hybrid); IMAP fallback = a normal IMAP account; shared / delegate mailboxes as store data
  (automapped ones hide on removal) and `@<mailbox>/…` folder trees; categories = tags (case-insensitive) with
  Outlook colours; Focused Inbox `focus:`; inbox rules with `RulePlacement`; automatic replies as plain text;
  rooms / room lists; To Do lists as task lists of the account's `exchange:<account>` PIM source; 18 requests,
  1 event `ExchangeChanged {areas}`; engine seams `ExchangeEngine` / `NegotiateAuth` and provider-neutral PIM
  shapes in `nail_api::exchange::{engine,pim}`; store v12 with APIs; stub crates `nail-proto-graph`,
  `nail-proto-ews` (mocks: feature `testing`), `nail-exchange`; slots `ui/src/features/exchange/`,
  `nail-config/src/widgets/exchange.rs`, `locales/*/{exchange,core-exchange,core-graph,core-ews}.ftl`). Served
  since WP95 (ADR 0077, below).
  Microsoft tokens are per resource: Graph scopes (`nail_auth::mail_scopes(microsoft, [Graph])`) and Outlook
  IMAP / EWS scopes are separate sign-ins.
- M3c integration (ADR 0077; packages ADRs 0073 Graph, 0074 EWS, 0075 common layer, 0076 UI): Exchange accounts
  run `exchange::sync::run` (one engine `Arc<dyn ExchangeEngine>` per account, also the outbox transport via trait
  upcasting; the server files the Sent copy); messages keep an id derived from their first server id, folders one
  from (mailbox, remote id); other mailboxes hang under `@<address>`; Exchange calendars are server-scheduled
  (answers via `respond_to_meeting`, never iMIP); rule edits and account changes re-place rules (`queue_sieve` →
  `settings::queue_rules`). `ServiceOptions::exchange` (`ExchangeHooks`): Autodiscover HTTP / DNS, the Microsoft
  lookup switch, an injected `NegotiateAuth`, a Graph endpoint for demos. `DiscoverAccount` carries
  `trusted_hosts` / `windows_sign_in` and answers `exchange` (prompts, automapped mailboxes); `StartOAuth` carries
  `protocol` (per-service scopes). demo-multi's Exchange accounts `exchange` (Graph) and `corp` (EWS) start
  `enabled=#false`; `exchange.spec.ts` switches one on or adds accounts through Autodiscover.

### M4a

- M4a contract: ADR 0079 (`nail_api::agents`: action kinds, policies — destructive kinds (Trash, permanent
  delete, PIM deletes) always ask, outgoing + rules ask by default and may be always-allowed per client / plug-in,
  drafts / flags / tags / PIM writes run without asking by default; `skip_draft_confirmation` is ignored —
  confirmations with attribution, summary, before / after; elicitation approves only non-destructive kinds; MCP
  tool table + write-tool args (`json-schema` feature) + prompts + `McpRateLimits`; plug-in permissions
  `mail.organize` … `mcp.expose`, hooks (budgets, veto → `SendVetoed` / `OverrideSendVeto`, banners via
  `GetMessagePluginAnnotations`), composer / attachment / link / MCP extensions (`RunPluginAction`,
  `RenderAttachmentPreview`, `ComposerEditRequested`), background jobs (`CronSchedule`, CPU quota),
  `nail.l10n`, binary fetch; 11 requests, 5 events; store v14; slots: `ui/src/features/agents/`,
  `nail-config/src/widgets/agents.rs`, `locales/*/{agents,core-agents,core-mcp}.ftl`; WP101–WP104 own
  `nail-mcp`+`nail-cli` / `nail-plugins` / `packages`+`examples`+plug-in & MCP user docs / UI).
- M4a integration (ADR 0084; packages ADRs 0080 MCP writes, 0081 plug-in host, 0082 SDK, 0083 UI): agent and
  plug-in writes share one path (`nail_mcp::ActorWrites` = the MCP write plans → policy → confirmation → Client API
  requests through the op queue); the core owns one `StoreBroker` (`Service::confirmation_broker`, woken by
  `DecideConfirmation`); revoke / uninstall cancel an actor's confirmations and policies; arrival hooks run after the
  user's rules (actions not awaited), before-send hooks in `SendDraft` (veto map in memory 10 min, `OverrideSendVeto`,
  content into the draft, `X-` headers on the built message), open hooks for `GetMessagePluginAnnotations`; the
  `clock-set` / `clock-advance` controls run due plug-in jobs (`Service::clock_moved`); plug-in tools appear in MCP
  `tools/list` for clients with their scopes. Core tests: `tests/m4a_wired.rs` (demo-multi, `multi_thread`).
- Post-M4a (ADR 0086): `PluginCatalogs::localize_manifest` resolves every `%id%` text of every contribution kind
  (a new contribution text must be added there, with a test); confirmed sends pin the draft's content-hash
  revision (`nail_store::draft_revision`, `SendDraft.expected_revision`), checked in the store transaction of each
  draft write on the send path (`Store::save_draft_at`, `Store::schedule_send_at`; mismatch = `DraftChanged` →
  `conflict` / `mcp-tool-error-draft-changed`).

### M4b

- M4b contract: ADR 0087 (`nail_api::desktop`: installation facts from the installers' registry values,
  updater settings / state machine with the policy winning (MSI-managed / group policy / portable / dev),
  tray / startup settings (Run key wins), default apps + Settings URI, first run, the desktop `nail plugin
  dev` endpoint (LoadDevPlugin only, bearer token in `ui-endpoint.json`), `DesktopHost` trait passed as
  `ServiceOptions::desktop`; 12 desktop-only requests, 3 events; `nail_api::mapi`: Simple MAPI messages,
  MAPI.h result codes, named pipe `\\.\pipe\nail-mapi-<SID>` with length-prefixed JSON frames,
  `Service::submit_mapi` → draft + `LaunchRequest::ComposeDraft`, never sent for a program; slots:
  `crates/nail-mapi` (WP111), `app/src-tauri/windows/` + `tests/integration/installer.rs` + `packaging/` + `scripts/` +
  `.github/workflows/` (WP112), rest of `app/src-tauri` (WP113), `ui/src/features/system/` + `system.ftl`
  (WP114); new deps tauri-plugin-updater (rustls only), tauri tray-icon / image-png, windows-sys,
  windows-registry).
- M4b integration (ADR 0092; packages ADRs 0088 MAPI DLL, 0089 installers / updates, 0090 shell, 0091 UI): a
  program's `MAPISendMail(W)` → `NailMapi.dll` (private copies of the files) → the shell's pipe → `submit_mapi` →
  draft + `ComposeDraft` → composer with the program's note; never sent. The pipe server must not disconnect
  before the client closed its end (`DisconnectNamedPipe` drops unread answers). UI update commands refetch
  `GetUpdateStatus` instead of writing their answer (events may be newer). Seeded desktop runs never touch the real
  registry / Run key / pipe and register `nail_test_shell` (tray item ids, `window-visible`) for the smoke tests;
  shell test variables: `NAIL_REGISTRY_ROOT`, `NAIL_UPDATE_ENDPOINT` + `NAIL_UPDATE_PUBKEY` (loopback only),
  `NAIL_MAPI_PIPE`, `NAIL_TEST_BACKGROUND_WINDOWS` (docs/dev-setup.md) — honoured only by builds with the
  `test-overrides` features (`npm run build:desktop`), never by installer builds. The real MSI install runs only in
  `msi-smoke.ps1` (elevated, part of the full local verification run).
- M4b review (ADR 0093): no machine-wide registration may name a user-writable file (the NSIS MAPI option copies
  the DLLs to `%ProgramFiles%\Nail MAPI` in one elevated `cmd.exe` and registers the copy); nothing elevated reads
  from `%TEMP%`; secrets go to the one step that needs them (the update key reaches only `tauri bundle`);
  release / signing / update-key procedures live in `docs/release.md`.

### M4c

- M4c contract: ADR 0094 (`nail_api::portability` — import mbox / EML / Maildir / Thunderbird / ICS / vCard,
  export, jobs with `PortabilityJobProgress` / `PortabilityJobFinished` and per-item reports, mail into "Local
  Folders" or through the account's queue, Thunderbird accounts / filters only proposed; `backup` — encrypted
  `.nailbackup`, verify, dry-run `PreviewRestore`; `recovery` — the vault recovery key (`VaultStatus.needs_recovery`);
  `smartcard` — PKCS#11 + `PinRequested` / `AnswerPinPrompt` (desktop only, PINs never stored); `palette` — recent
  actions (served); `print` — print jobs + `#/print/<id>` view with `print.*` theme parts, PDF via
  `DesktopHost::print_to_pdf` (served); `diagnostics` — exact manifest, no mail by default; `PickPath`;
  `Identity.send_as`, `send_with_progress` / `SendProgress`, store v15 server threads). The rest answers
  `unsupported` (`m4c-not-ready`) until WP125. Slots: WP121 `nail-portability`, WP122 vault / store / pgp / smime /
  `nail-pkcs11` + `[patch.crates-io]`, WP123 Graph / Gmail / EWS / exchange + `nail-bench` + `e2e/perf/`, WP124
  `ui/src/features/{portability,palette,print}` + security additions.
- M4c integration (ADR 0099; packages ADRs 0095 data protection + smartcards, 0096 portability, 0097
  performance + leftovers, 0098 UI): imports into an account use its existing folders only
  (`folder-merged`; new folders only in Local Folders); restores replace config files through
  `ConfigManager::replace_file` (configuration backups) and merge the rest; a locked data directory
  (encrypted database, key gone) runs on an in-memory stand-in with engines off and opens after a restart;
  smartcard keys sign / decrypt wherever software keys do (`SmartcardCtl` is both keyrings' resolver; PIN
  prompts over events, card work on blocking threads); PDF files through a hidden print window; seeded runs
  keep secrets in `<data-dir>/demo-keychain.json`. Version `1.0.0-rc.1`; `CHANGELOG.md`,
  `docs/release-checklist.md` (human gates).

### M5a

- M5a contract: ADR 0102 (`nail_api::appearance`: built-in themes `defaults/themes/<id>.kdl` + user themes
  `<config-dir>/themes/<id>.kdl`; the selection lives in the user's `theme.kdl`: `extends` = fixed theme,
  `appearance follow-system= light= dark= density=`, overrides = tokens `font-size "body"`, `radius "md"`,
  `color "accent"`; `active_theme` rule (Follow Windows → high contrast / dark / light of the pair); density =
  token variant `compact=` → `modes["compact"]` under `:root[data-nail-density="compact"]` + `app[density=…]`
  part condition; token schema `token_schema()` checked by nail-config `tests/integration/defaults.rs`; icons = Lucide names
  (`nail_api::icons`, legacy names mapped); `ListThemes` / `SetTheme` / `SetThemePreferences` → `Themes`,
  `ThemeChanged`; `SystemAppearanceSource` in `ServiceOptions::system_appearance`). The core answered
  `unsupported` until the integration (served since WP155, below). Slots: WP151 `defaults/themes/` + `defaults/theme.kdl` +
  `nail-config/tests/integration/theme_contrast.rs`; WP152 rest of `nail-config` + `nail-core/src/appearance.rs`; WP153 `ui/` +
  `locales/`; WP154 `e2e/visual/` + `scripts/visual-review/`.
- M5a integration (ADR 0107; packages ADRs 0103 themes + contrast test, 0104 selection / user themes / Follow
  Windows, 0105 UI skin / Lucide / mail panes / appearance page, 0106 visual regression): no theme.kdl = Follow
  Windows with Frost / Graphite (`nail_config::default_selected_theme()`); an accent override sends `ThemeChanged`
  before `ConfigChanged`. Seeded runs see a light OS (`demo_options`); never rely on the machine's mode in tests.
  `defaults/theme.kdl` has no rules for the parts `ui/src/theme/skin.ts` styles and no `icons` (Lucide) — a new
  default part rule's colours must be in the pair table of `tests/integration/theme_contrast.rs`; input-like parts use
  `border "$border.control"`. `ReportSystemAppearance` is ignored while the core watches the OS.
  `GetMessageAttachment` (base64, ≤ 64 MiB) / `SaveAttachment` (desktop only, absolute path) /
  `OpenAttachment` (ADR 0211, desktop only: `attachments.rs` `OpenedFiles` writes `<data dir>/opened-attachments/
  <unique>/<name>` (`nail_util::file_name::safe_attachment_name`: ≤ 120 characters, the extension kept), marked
  as downloaded (`Zone.Identifier` stream on Windows, `com.apple.quarantine` on macOS; a failure is logged), cleared
  at start and shutdown, pruned after a day; the host's `open_file` / `open_link` run on a blocking thread). Remote
  sessions get `unsupported` for every `DesktopOnly` request, so the UI takes its browser path (download).

### M5b

- M5b contract: ADR 0109 (views = layout windows shown in `view-host`, `nav-rail` from `rail`, badges;
  `view.show "<view>"` + aliases `view.mail` … (`ctrl+1` … `ctrl+4`, `g m`), opening the view's window while the main
  window has no `view-host`; toolbar overflow (`rank`, `display`, `more {}`, `hide-disabled`, `overflow`), menu
  `header`; folder-pane sections (Favorites, accounts with avatar-palette colour slots, smart folders only when present,
  collapsed in UI state); `list-header` + ListFilter; the settings page (`settings-page` section, groups General /
  Look & feel / Security / Extensions, already holding every settings tab's widget; search index from
  `Feature.settings`); every registered action has an icon (layout `actions` or `ActionInfo.icon`); UI state in
  `<config-dir>/ui-state.json` (GetUiState / SetUiState / UiStateChanged, served); remote sessions follow their own
  browser's light / dark mode (served)). The default layout has the views / rail / page sections but unchanged windows
  until WP165. Slots: WP161 `features/shell/` + shell.ftl, WP162 `widgets/` + `theme/skin.ts` + app.ftl, WP163
  `features/settings/` + the `settings` export of every feature but pim + settings.ftl, WP164 `features/pim/` + pim.ftl.
- M5b integration (ADR 0114; packages ADRs 0110 shell, 0111 mail view, 0112 settings page, 0113 calendar view): the default
  main window is `nav-rail` + `view-host` (plus config errors / status bar); the M5a panes live in `window "mail"`
  (grouped folder-tree, list-header first in the list pane); no main toolbar (palette, folder pane, rail instead);
  settings window = `settings-page` (+ section `calendar` with `pim-settings`); `pim.*.open` / `settings.open` alias
  `view.show`. E2E: views are regions "`<View>` view", Settings sections via the page nav (`e2e/support/views.ts`),
  window 1280 × 1000, the last view survives reloads (switch to Mail first). Split `auto` = content width.
  Pre-rail user layouts keep their main window (views open as windows) and get the new default offered once through
  the merge dialog. `ThemeInfo.preview` (a theme's own colours for the gallery); the UI negotiates browser languages
  only against non-empty catalogs (an empty `locales/de` keeps dates English).

### M5c

- M5c contract: ADR 0116 (window ids `<kind>` / `<kind>:<instance>` in `UiState.windows`, z-order topmost last,
  `focusWindow`; WindowSpec resolved as defaults → `Feature.windows` (`{ confirmation: true }` = the only modal windows)
  → `layout.kdl` `window` properties `size` / `min-size` / `modal` / `resizable` / `pop-out` / `instances`; remembered
  state per kind in `<config-dir>/window-state.json` (versioned; GetWindowStates / SetWindowState / ResetWindowStates /
  WindowStateChanged, served); desktop pop-outs (PopOutWindow / ReturnPopOut / ClosePopOut / FocusPopOut / ListPopOuts /
  PopOutChanged through `DesktopHost::open_pop_out` …, served by the core; the shell's trait methods are WP173's; a
  pop-out webview loads `#/window/<id>` and reads its `context` from ListPopOuts); `UiState.composers` for further
  composers). The default layout sizes every secondary window, `composer` has `instances="multiple"`. Slots: WP171
  `ui/src/layout/` + `features/windows/` + windows.ftl, WP172 `features/composer/` + `windows` registrations in other
  features, WP173 `app/src-tauri/` + `features/popout/` + popout.ftl, WP175 `nail-core/tests/{gmail,exchange}.rs` + the
  Gmail / Exchange engine sources.
- M5c integration (ADR 0121; packages ADRs 0117 window manager, 0118 non-modal windows + several composers, 0119
  desktop pop-outs, 0120 Gmail / Exchange sync races): every dialog is a window of the window manager (also plug-in
  dialogs, the send veto, remote re-authentication, "Delete permanently?"); only confirmations are modal and they block
  only their owner (`modalOwner`: same instance key, else the window focused when it opened, else the main window —
  page-modal = `data-owner="main"`, scrim below every window, the only `aria-modal`); modal windows stack above the
  others. Composers are `composer:<draft|wN>` windows titled by their subject; `UiState.composer` mirrors the focused
  one. Skins `WINDOWS_SKIN_CSS` / `COMPOSER_SKIN_CSS` follow the shared skin; window sizes come only from specs
  (`layout.kdl` `size=` / `min-size=`, `Feature.windows`), never from theme rules. API messages are stored with their
  remote id / Exchange / Gmail data in one transaction (`Store::merge_with_remote`, `ingest_with_remote`).

### Q1

- Q1 integration (ADR 0129; packages ADRs 0124 q-rust-a, 0125 q-rust-b, 0126 q-rust-c, 0127 q-ts-rest, 0128 q-ts-ui):
  `npm run check` is green with 0 warnings and blocks in the pre-push hook; `nail serve` without remote login answers
  `POST /api/auth` with `204` (`nail_api::remote::NO_LOGIN_STATUS`); `SearchIndex::open_with` / `PimIndex::open_with`
  borrow the wrapper; the Vite build splits the initial code into `vendor`, `vendor-ui`, `catalogs`, `default-theme`
  and size-capped `app` chunks with `strictExecutionOrder` (the mock core loads only with `?mock=1`); rolldown's load-dependent plug-in timing
  notice is off (`checks.bundlerTimings`). Vite configs that import a symlinked workspace package keep
  `resolve.preserveSymlinks: true` (`ui/`, `packages/create-nail-plugin`; needed for checkouts inside cloud-synced folders such as OneDrive).

### M5d

- M5d contract: ADR 0131 (layout edits = new `LayoutPatch` kinds through `UpdateLayout` (+ `base_revision`); `hidden=`
  on layout nodes; `presets` section with four default mail presets; actions `layout.customize` / `toolbar.customize`,
  `menu "context:toolbar"`; theme edits `EditTheme` / `DuplicateTheme` / `RenameTheme` / `DeleteTheme` /
  `GetThemeDetails` on user themes and the user's `theme.kdl`; undo history per scope `layout` / `appearance` in
  nail-config (every write of those files, 50 entries, in memory), `GetEditHistory` / `UndoEdit` / `RedoEdit`,
  `EditHistoryChanged`; conflicts = the file's revision changed on disk → `conflict` / `edit-issue-conflict`, undo
  `force` backs up first). The new patches and theme operations answer `unsupported` / `edit-issue-not-ready` until
  WP184. Slots: WP181 `features/layout-editor/` + `layout/LayoutRenderer.tsx` / `LayoutChrome.ts` + the settings-page
  placement in `defaults/layout.kdl`; WP182 `features/toolbar-editor/` + `widgets/Toolbar.tsx` / `toolbarModel.ts`;
  WP183 `features/appearance/` + the inspector's "Edit style"; WP184 `crates/nail-config/`.
- M5d integration (ADR 0137; packages ADRs 0133 layout editor, 0134 toolbar customizer, 0135 appearance + theme editor,
  0136 write-back): every patch and theme operation is served (no `edit-issue-not-ready`). Mounts: the View menu =
  right-click on the navigation rail (`menu "context:nav-rail"`, context part `nav-rail`), the command palette
  (`layout.customize`, `toolbar.customize`, `theme.edit`, `theme.new`), Settings → Layout & toolbars
  (`layout-editor-settings`, `toolbar-editor-settings`) and → Appearance, right-click on a toolbar. Theme ids from
  names: NFKD without combining marks, `theme-` before a non-letter start, ≤ 60 chars — core and UI alike. A first
  `UpdateLayout` creates `layout.kdl`, so undoing it removes the file. E2E: `m5d.spec.ts`; the a11y window sweep
  covers the editors; visual screens `layout-editor`, `toolbar-customizer`, `appearance`, `theme-editor` (22 then; P2 adds `conversation`, `conversation-expanded`: 24; ADR 0190 `connection-log`, `error-details`: 26).

### P1

- P1 contract (ADR 0139): HTML mail broke because nail-mime's sanitizer drops `<style>` / `<head>` / `class` / body
  attributes and nobody resolves `cid:` (the srcdoc frame also inherits the page CSP, which has no `cid:`); the
  responsive standard (8 viewport sizes, windows at min-size and resized; no clipped text, overlaps, page scroll) is
  checked with `e2e/support/responsive.ts` plus a screenshot review; shared dialog / form rules go into
  `ui/src/theme/skinResponsive.ts` (after every feature skin, before the theme's part rules).
- P1 integration (ADR 0144; packages ADRs 0140 HTML mail, 0141 windows / dialogs / settings, 0142 views + editors, 0143
  test stability): mail bodies go through `nail_mime::sanitize_mail_html` (style sheets, classes, `cid:` → `data:`);
  layouts follow their window / card width through container queries, never the viewport; split panes with a fixed
  size shrink to their `min-sizes`; a dialog's last button row is sticky (one row at the end, not several). E2E:
  `p1-mail.spec.ts`, `p1-windows.spec.ts` (coverage = the a11y window sweep's dialog list), `p1-views.spec.ts`; a new
  dialog must be listed in one of them. Avoid `:has()` with descendant searches in skins (jsdom / axe cost).
- Control widths (ADR 0160): text-like controls (`form.input` / `form.select` / `form.textarea`) fill their field's
  column or block by default (`theme/skin.ts`: `width: 100%`, `flex-basis: content` so a flex row keeps their content
  as basis); a control that is small on purpose carries `data-width="short" | "medium" | "content"` (on the control or
  its picker's root; `CONTROL_WIDTHS`, `SelectField width=`, `NumberField` and number / time inputs are `short`); rows
  of controls side by side are listed in `skinResponsive.ts` `FIELD_ROWS`. The responsive helper's `undersized-control`
  check fails a control left at the browser's default width (free room beside it, or short of its column's shared right
  edge); `p1-windows.spec.ts` has a `pim` group (the PIM dialogs) and `expectLinedUp` for To / Cc / Bcc / Subject,
  account setup, rule editor, event and contact editor fields.
- Accent in High contrast (ADR 0161): the user's accent override is dropped while the active theme's kind is
  `high-contrast` (fixed, Follow Windows, user themes extending it; `nail_api::appearance::accent_ignored`, UI
  `accentIgnored`); `theme.kdl` keeps the value; Settings → Appearance disables the accent with a note.
- Inline images (ADR 0162): `AttachmentInfo.shown_in_body` = the sanitized HTML body keeps a `cid:` reference to the
  part and it is an image the reader embeds (`SanitizedHtml::inline_shown`); the reader's `widgets/AttachmentList.tsx`
  hides those cards behind "Show all attachments (N)" (`aria-expanded`); `has_attachments`, plug-in bodies and the
  print view leave them out too. `inline` stays the header guess.
- P1 verify (ADR 0147): a one-line (`nowrap`) label belongs in a column sized by its text (`max-content`), never in a
  `minmax(0, 1fr)` column that can shrink under it (the text runs under the next control; the helper's `overflowing`
  check finds it).

### P2

- P2 contract (ADR 0148): a conversation listed in a folder = the thread's messages there + the user's own messages
  of the thread from the same accounts' Sent folders (`from_me`); drafts never join (Drafts lists each draft alone);
  without a folder every folder but Drafts / Trash / Junk. "me" comes from the accounts' identities. The default
  layout lists conversations (`message-list threads="collapsed"`; `expandable` = Design B, `expanded` its old name);
  a conversation row selects its newest message (`ThreadSummary.latest_message`, found by `findSummary`). The
  reader's strip shows the newest three messages and folds the rest ("N earlier messages"), styled by the UI skin
  (no `thread-view.*` rules in defaults/theme.kdl). E2E row counts are conversation counts (demo-multi unified
  inbox 14, demo inbox 11). Slots: WP201 core (nail-store, nail-core conversations.rs / mail.rs), WP202 list
  (widgets/MessageList*, messageListSkin.ts, template/, features/conversation-list, list keys), WP203 reader
  (widgets/ThreadView*, threadViewSkin.ts, features/conversation-reader, reader stack + keys), WP204 e2e
  (p2.spec.ts, visual screens, richer demo threads, userDocs mail); both UI packages regenerate the layout
  fixtures / goldens, the integrator regenerates them after merging.
- P2 integration (ADR 0153; packages ADRs 0149 core, 0150 list, 0151 reader, 0152 demo conversations + e2e): the
  default reader is `thread-view mode="cards"` (toolbar + feed, `sizes="auto 1fr"`); the subject lives in the feed's
  `thread-view.subject` h1 (or `message-view.header.subject` when a message shows alone, `data-mode="single"`), so
  e2e waits on `READER_SUBJECT` from `e2e/support/views.ts`. Strip-era user layouts keep the strip and get a
  one-time offer. Seeds of `nail serve` include the demo conversations (`DemoMail::WithConversations`): demo-multi
  unified inbox 17 rows, demo inbox 14, work inbox 15, demo Sent 5; Nightingale counts 7 (Inbox + Sent); core tests
  keep the plain corpus. E2E: `p2.spec.ts`, `p2-list.spec.ts`, `p2-quickwin.spec.ts` (strip + offer).
- P2 merge (ADR 0163): the shell's updater announces changes one at a time (`Shared::notify_order`; the core's
  notifier reads the state itself) and a downloaded release stays ready across later checks; the UI cancels a running
  `GetUpdateStatus` on `UpdateStatusChanged`. The mock Graph / EWS tenants' dates are absolute (2026-10-05 …): a spec
  that syncs them pins the core clock (`control(server, "clock-set", { at })`, see `exchange.spec.ts`).

### P3

- P3 contract (ADR 0164): `ApplyMailAction { targets, action }` acts Gmail-like on conversations (`MailAction::reach`:
  Archive / Move / Snooze / Junk = the listed folder's messages, Delete / read / tags / unflag = every message the row
  counts incl. Sent replies, Flag = the newest not written by the user, Delete permanently only in Trash / Junk); one
  batch, one undo (`UndoMailAction`, `mail_batches`); remote sessions act within their grant (never refused for hidden
  messages). Until WP-actions-core the core's stub forwards per message without undo; the UI mock implements all of
  it. Schema v17: `thread_activity` (WP-perf: v18 maintenance, `ListThreads` on it, `thread-page-p95-ms` ≤ 10).
  Mail frames: local `sandbox="allow-same-origin"` (never scripts), remote a hash-pinned height script on the sandbox
  origin (never same-origin). Since ADR 0212 both run the one frame script in an opaque origin (see "After Q2").
- P3 integration (ADR 0169; packages ADRs 0165 actions core, 0166 thread-activity speed, 0167 actions UI, 0168 card
  height): every row / toolbar / key / menu action acts on the conversation through one `ApplyMailAction` batch with
  undo (toast, `z`); a card's own actions (its More menu) act on that message; Delete permanently only in Trash /
  Junk, asked with the count. New default keys `#` delete, Shift+I / Shift+U read / unread, `!` junk, `l` labels,
  `z` undo. MCP `update_messages` / `delete_messages` and plug-in `nail.mail.update` / `delete` take
  `conversations` (SDK `PluginMailTargets`). Schema stays v18 (no v19). HTML mail frames are as tall as their mail
  (no 40vh minimum). E2E: `p3-actions.spec.ts`, `p3-card-height.spec.ts`; `thread-page-p95-ms` budget 10.

### Q2

- Q2 contract (ADR 0171): SSOT / ODR / DRY check = jscpd 5 (≥ 50 tokens, ≥ 5 lines; code + CSS-in-TS) + the SSOT checks
  (mirror comments, `scripts/duplicates/mirrors.json`, Rust ↔ TS constants and string lists, constants defined twice,
  one English text under several Fluent ids, colours / lengths in CSS-in-TS, repeated magic numbers). Ratchet: the
  baselines in `scripts/duplicates/` record the findings at the contract, new ones fail (hooks: those touching the
  files); packages never edit the baselines; a non-violation goes into `allow.json` with its reason (`pinnedBy` = the
  test pinning a Rust ↔ TS pair). Contract constants for TS come from `nail_api::ts_constants` (`constants.ts`).
  Packages: WP-rust-core, WP-rust-engines (+ clones shared by core and engine crates), WP-ui, WP-mirrors-tooling (every
  Rust ↔ TS mirror, packages / examples / e2e / scripts); `scripts/lib/duplicates/owners.mjs` assigns each finding.
- Q2 integration (ADR 0176; packages ADRs 0172 rust-core, 0173 rust-engines, 0174 UI, 0175 mirrors / tooling): 2,076
  findings → 0, the baselines are deleted and the check blocks (`npm run check` `--strict`, hooks `--files`, the pre-push hook through
  `npm run check`). Catalog tests use `nail_config::l10n::assert_message_ids_in_catalog`; nail-itip / nail-pgp render
  `itip.ftl` / `core-crypto.ftl` alone, so those keep their shared texts as definitions and `common.ftl` refers to them;
  Rust code that builds a bundle from one core catalog must add `common.ftl` (references). `Feature.windows` gives sizes
  only for windows `defaults/layout.kdl` does not size (`features/windowSizes.test.ts`). Debounces use
  `state/debounce` (`TYPING_PAUSE_MS`). Examples and templates build with `nail-plugin build`. The rules UI ports
  (print days, PIN / smartcard, sync, triage, …) are checked against `crates/nail-api/fixtures/ts-vectors/`.
- Merge after Q2 (ADR 0185): the HTTP clients log through `nail_net::api::ApiClient::with_tap` /
  `nail_net::http::send_logged` / `hide_credential` (feature `http` depends on `nail-connlog`); line clients log
  after `nail_net::tls::connect`; `Service::protocol_failed` = `engine_failed` with details from the error;
  `nail_api::connlog_admin_requests!`. `NAIL_DEMO_NOW` (RFC 3339, seeds only) pins demo-multi's calendar dates and
  demo clock (`StartOptions.demoNow` in e2e; the visual suite uses `MAIN_TIME`). Every desktop e2e launch gets its
  own `WEBVIEW2_USER_DATA_FOLDER`.

### After Q2

- Fixes from the maintainer's review (ADRs 0180–0184): discovery ranks IMAP before POP3; a window the user has not placed is
  re-placed for every page size (`WindowFrame` `placed` vs opening inputs); only `SELECTABLE_PARTS`
  (`ui/src/theme/selection.ts`) and fields are selectable; `folder-tree` `check-mail` button, `sync.now` = every
  account, `RELOAD_KEYS` never reload; one `contextmenu` handler (Nail's menu or none; `context:text` /
  `context:folder-tree`), WebView2 default menus off (`app/src-tauri/src/webview_menus.rs`); shell test controls
  `default-context-menus`, `resize-main:<w>x<h>`, `resize-pop-outs:<w>x<h>`.
- Connection log (ADR 0190): every protocol client logs through a `nail_connlog` tap (IMAP / SMTP / POP3 /
  ManageSieve at their command layer, the HTTP clients one request + one response line, OAuth token requests,
  discovery + Autodiscover); the core gives each engine its scope's tap (`Service::account_tap`, `connlog_tap`) and
  keeps rings of 2,000 entries per scope in memory (`connlog.rs`); "Keep connection log on disk" (off by default)
  mirrors to `<data-dir>/logs/connections/`, turning it off deletes the folder. Remote sessions need `admin`; MCP and
  plug-ins never see it. New redaction rules go into `nail-connlog` only (one redactor, also for the diagnostics
  bundle and app.log). `ErrorDetails` (step from the failing command, its server answer) ride on SyncFailed /
  AccountStatus / SendStatus; the last error per account and folder is stored (`sync_errors`, schema v19) and cleared
  by the next success (`Service::engine_failed` / `engine_online`, `report_pass`). The binaries attach
  `<data-dir>/logs/app.log` (`nail_core::logs::attach_file`, redacted, rotated at 5 MiB).
- Resilient IMAP sync (ADR 0191): one refused / unreadable / withheld / oversized message is skipped and recorded
  (`sync_skipped`, schema v19) in the store call that moves the checkpoint past it, and retried by later passes
  (`retry_skipped`); only mailbox-level refusals or more than five failures fail a batch.
- HTML mail fills the reader (ADR 0193): a message column with an HTML body and the card feed have no maximum width,
  so the frame follows the window; the reading width (`READER_MEASURE`, the theme's `message max-width`) applies only
  to plain text and, inside the frame, to mail without its own design.
- Show source (ADR 0194): `GetMessageSource` (`nail_api::message_source`; core `message_source.rs` over
  `attachments::downloaded_raw`, MIME in `nail_mime::{original_source, decoded_source}`) answers the original text and
  a decoded view (header fields decoded, text parts decoded, other parts as `Omitted` chunks), each cut at 4 MiB;
  remote sessions need `raw-source`. UI slot `ui/src/features/message-source/` (action `source.message`, Ctrl+U,
  window `message-source:<n>` sized by the connection log's `LOG_WINDOW`).
- Disguised senders (ADR 0195): `nail_mime::sender::sender_warnings` (look-alike domain via the link check's
  `lookalike` plus internationalized top-level domains that fold to ASCII; display names with full-width /
  mathematical letters or invisible characters) yields `MessageWarning::LookalikeSender`, first in
  `links::message_warnings`; the reader banner (`features/security/Warnings.tsx`) lists it first.
- Folder management (ADR 0196): `CreateFolder` / `RenameFolder` / `MoveFolder` / `DeleteFolder`
  (`nail_api::folders`, core `folders.rs`) queue `FolderOp`s in `folder_ops` (schema v20, `nail-store/folder_ops.rs`),
  replayed first in `replay::replay_account` through `OpExecutor::folder_change` (IMAP / local in `replay.rs`,
  Exchange via `ExchangeMailEngine::folder_write`); the store changes only after the server confirmed. Renames re-path
  in place (`Store::move_folder_tree`), IMAP mirroring matches by path (`ids::unique_folder_id`, `folders.delimiter`),
  config paths follow (`folders::rewrite_config`). UI slot `ui/src/features/folders/`, `state/queuedOps.ts`.
- README and repository (ADRs 0197, 0198): `README.md` with the animated banner and GIFs from `docs/media/`
  (recorded by `e2e/readme/`); GitHub remote `github` in the master (ADR 0205); public commit identity checked by
  `scripts/check-private.mjs` (commit-msg and pre-push); license AGPL-3.0-or-later with a contributor license agreement (dual licensing), plug-in kit and examples MIT.
- Personal setup out of the repository (ADRs 0199, 0234): the master is the checkout with `NAIL_CHECKOUT_ROLE=master`
  (environment or gitignored `.env.local`, `scripts/lib/work-folder.mjs` `localSettings` / `isMaster`); work-folder
  names from `NAIL_WORK_FOLDER_PREFIX` / `NAIL_WORK_BRANCH_PREFIX`; `nail-wave` takes its folders as args; your local
  setup (paths, remotes) goes in an untracked `CLAUDE.local.md`, the lead's running status in the gitignored
  `.claude/local/`; the private-data guard reads its patterns only from the files `NAIL_PRIVATE_PATTERNS`
  lists (`scripts/lib/work-folder.mjs` `pathListSetting`; `pathSetting` reads `NAIL_RELEASES_DIR` from the same sources).
- Commit messages (ADR 0200): Conventional Commits checked by the commit-msg hook (`scripts/check-commit-msg.mjs`, rules
  in `scripts/lib/commit-message.mjs`, also used by `check-private.mjs` for the message text); no session lines,
  claude.ai links or internal vocabulary.
- No hosted CI (ADR 0201): no `.github/workflows/`; the pre-push hook runs `npm run check` (ADR 0205: in a work folder or plain clone), merges and releases need the
  full local run (`docs/dev-setup.md` "Verification (no hosted CI)"); releases are built, signed and published locally
  (`docs/release.md`).
- Platforms beyond Windows (ADR 0202): `nail_api::platform` (`Os`, `PlatformFeature`, `PlatformInfo`, `OS_MESSAGE_ARG`)
  in the `GetConfig` answer, desktop features only with a desktop host and never for remote sessions; the UI's
  `ui/src/state/platform.ts` (`usePlatformFeature`) and `SettingsWidgetInfo.requires` / `platformLabels`
  (`ui/src/layout/settingsIndex.ts`); every Fluent message gets `$os` (`nail-config` `fluent_args`, the UI's
  `createLocalizer`); `DesktopHost::print_to_pdf` exists in the shell on Windows only, announced by the
  desktop feature `print-to-pdf` (the print dialog asks for no PDF path without it; `pick_path` everywhere, `rfd` off
  Windows, ADR 0211); Linux / macOS bundles in `app/src-tauri/tauri.{linux,macos}.conf.json`; Linux checks in WSL2 (`docs/dev-setup.md`).
- Links in mail (ADR 0206): no click navigates a mail frame. Every frame posts `FRAME_LINK_MESSAGE` from the
  hash-pinned `FRAME_SCRIPT` (ADR 0212). `OpenLink` (`nail_api::links`, `nail_core::links`) answers `Opened` (the desktop host's
  `open_link`, `ShellExecuteW`; test runs record links for the `opened-links` test control), `OpenInBrowser` (web mode,
  every remote session: a new tab with `noopener,noreferrer`) or `Compose` (`mailto:`, the composer). The reader's
  status overlay (`message-view.link-dock` / `.link-status`, `ui/src/widgets/ReaderLinks.tsx`) shows the hovered
  link's target and its `MessageWarning`; a flagged link asks first (`mail-open-link`). The warnings banner
  (`features/security/Warnings.tsx`, `model.ts` `warningEntries` / `shownWarningEntries`, `MAX_SHOWN_WARNINGS`)
  groups identical link warnings and shows a few entries until "Show all". ADR 0211: the URLs of a plain-text body
  are anchors too (`plainTextLinks.ts`, `message-view.text-link`), numbered -1 and never flagged; `open` on macOS
  is waited for and its failure reported.
- Only the master publishes (ADR 0205): `.githooks/pre-push` runs `scripts/pre-push.mjs`, which asks
  `scripts/lib/push-plan.mjs` `pushPlan` (checkout role: master / work folder / plain clone, remote URL: local path or
  network) what to run: work folder to master = guard on the pushed commits + `npm run check`; master to the public
  remote (`main` and release tags only) = guard on the pushed commits and every tracked file + `cargo deny check
  licenses`; plain clone = guard + `npm run check`; anything else is refused. The master's rustc wrapper lets
  `rustc -vV` and the target query through for `cargo metadata`; `guard-master` sets its `core.hooksPath`.
  `release:publish` pushes through the master (`publishPushes`). ADR 0210: one update address, GitHub's latest
  release (`<repository>/releases/latest/download/latest.json`); `release:publish` creates the release `vX.Y.Z` with
  every built file and `latest.json` and marks it Latest (`lib/release.mjs` `githubReleaseCommands`; a pre-release
  never is); no update channels (setting, policy value, rolling releases) any more. ADR 0208: branches are rebased; the `linear` step
  (`scripts/check-linear.mjs`) refuses merge commits on pushes to and from the master.
- Dependency advisories (ADR 0209): zip 9.2; `PluginPackage::read` (`crates/nail-plugins/src/package.rs`) and
  `BackupArchive::open` (`crates/nail-portability/src/backup/restore.rs`) refuse `has_duplicate_names()` and call
  `validate_header_consistency()` before reading any entry; neither extracts to disk. A restored plug-in's id passes
  `nail_api::plugins::is_plugin_id` (`nail-core` `portability/backup.rs` `merge_plugin`). Crafted-archive tests patch names with
  `nail_testkit::bytes::replace_first`. `release:prepare` refuses open
  Dependabot alerts (`scripts/lib/release.mjs` `dependabotAlertsArgs` / `openAlerts`, through `gh`) and runs
  `ADVISORY_CHECKS` (`npm run check -- --advisories`, `npm audit --omit=dev`). Accepted risks: `glib` 0.18 (Linux,
  Tauri 2's GTK 3), `crypto-bigint` 0.5 (`deny.toml` ignore), `minimatch` (development).
- The desktop window stays alive (ADR 0207): `app/src-tauri/src/webview_health.rs` subscribes to WebView2
  `ProcessFailed` for every webview (from `on_page_load`, once per label; `forget` on `Destroyed`), logs kind / reason /
  exit code, reloads a dead or hung page with back-off (0 / 5 / 30 s, at most 3 per 15 min; `Recovery`), gives up with
  a native message (`shell-window-failed`, `error_box` in `lib.rs`); pings the main page with `eval_with_callback` when
  the window comes up or gets the focus (10 s, at most once a minute); shell test control `webview-health`. The page
  reports to `app.log` through `ReportUiDiagnostics` (`UiReport`: `started`, `problem`, `memory`;
  `ui/src/state/pageDiagnostics.ts`, `crates/nail-core/src/ui_log.rs`, target `nail_ui`, capped per minute on both
  sides); `ui/src/PageErrorBoundary.tsx` around the shell; action `system.reload` (Ctrl+Shift+R); bounded page lists
  through `ui/src/state/bounded.ts` `pushBounded` (plug-in and PIM toasts).
- Mail frames run one script (ADR 0212): every mail frame is `sandbox="allow-scripts"` with an opaque origin and runs
  only `FRAME_SCRIPT` (`crates/nail-api/src/mail_frame.rs`, exported to TypeScript with `FRAME_SCRIPT_SOURCE`, its
  CSP hash), which posts the height, links and context-menu requests to the origin in the root's `data-nail-parent`
  and selects all on request. `ui/src/theme/reader.ts` `readerDocument` writes the attribute, the script and its hash
  into the local document; `nail_server::sandbox::document` does the same for the remote UI; the app's CSP names the
  hash (`app_csp`; `tauri.conf.json`, pinned by `shell.rs`'s tests). `ui/src/widgets/MailFrame.tsx`
  `useFrameMessages` serves both frames; a menu request becomes `FRAME_MENU_EVENT` on the `<iframe>`, which
  `ContextMenuHost` turns into the text menu (Copy via the clipboard API, Select all posted to the frame). The
  script's behaviour is tested in jsdom (`ui/src/theme/frameScript.test.ts`); e2e has a `webkit` project for the
  engine-dependent specs.
- One integration-test binary per crate except `nail-core` (ADR 0213): a crate with two or more test files builds them as modules of
  `tests/integration/main.rs` (shared helpers in `tests/integration/common/`); one file's tests run with
  `cargo test -p <crate> --test integration <file>::`.
- Faster builds (ADR 0214): `ensureCargoJobs` (`scripts/lib/cargo.mjs`) sets `CARGO_BUILD_JOBS` from the free memory
  for `npm run check`, `release:prepare`, `build-installer.mjs` and `build:desktop` (an explicit value wins); the
  release checks run e2e on the `nail` that `cargo test --workspace` built.
- The Simple MAPI protocol in its own crate (ADR 0215): `nail-mapi` depends on `nail-mapi-protocol`, so the x64 and
  x86 DLL release builds skip `nail-api` (18 s / 13 s cold instead of about 7.5 min each).
- Dependency advisories before 0.8.5 (ADR 0216): ammonia 4.2.5, lettre 0.11.24, rmcp 3.11.0 (workspace minimums);
  `nail-mime` takes ammonia from the workspace; chrono / chrono-tz accepted as unmaintained in `deny.toml`.
- Continuing a draft from a Drafts folder: `EditDraftMessage` (`nail-core` `draft_edit.rs`) answers `DraftSaved` with
  the draft whose server copy the message is (`Store::draft_with_server_copy`, folder + Message-ID), else imports the
  message into a new draft (identity of its account by `From`, recipients incl. `Bcc`, subject, HTML / text,
  attachments with the `Content-ID` of inline images, reply context from `In-Reply-To`) whose server copy it is, so
  the next upload deletes it (`draft_copy_removal_in` finds a foreign copy by Message-ID); a message without one is
  replaced by Nail's copy at once. UI: `mail.continue-draft` (`isDraftMessage`: `flags.draft` or a Drafts-role folder,
  `continueDraftMessage` → `openRichDraft`); `conversation.open-in-reader` (double-click, Enter) runs it for drafts.
  The Outbox favorite also shows while saved drafts exist.
- MCP drafts by message id and declined forms (ADR 0217): `update_draft` / `send_message` resolve a `draft_id` that is
  no draft id as a readable message flagged `\Draft` or in a Drafts folder, through `McpData::draft_for_message`
  (`EditDraftMessage`); an elicitation *decline* leaves the decision to Nail's confirmation, only `approve: false`
  denies.

### R1

- Rules on demand (ADR 0219): `RunRules { rule_ids, message_ids, folder_id }` → `RulesRan` (core `rules.rs`
  `run_rules_now` / `rules_to_run`; `RunRule` runs through it): the rules in file order, each its own manual run
  (`run_one_rule`), every id checked first. MCP `run_rules` (`nail-mcp` `writes/rules.rs`; `nail_api::mcp::tools`
  `RunRulesArgs`, `rule_action_kind`, `run_rules_kind`): policy by the rules' strongest action, scopes of every
  action kind. UI: `features/rules/api.ts` `runRules` / `runRule` with `RuleRunTarget`; mock `features/rules/mock.ts`.
- Live search (ADR 0219): `LIVE_SEARCH_PAUSE_MS` and `useDebouncedAction` in `ui/src/state/debounce.ts`; UI slot
  `ui/src/features/search/`, texts `search.ftl`.
- Running rules from the UI (ADR 0221; the run panel was replaced by the footer in R2, ADR 0223): `features/rules/RunPanel.tsx` (the run panel under the rule list: the edited
  rule or the rules checked in the list, `picked` in `store.ts`, on their own mail / the open folder / the selected
  messages), `runTargets.ts` (targets, outcome, undo of every run of one click), `runMenu.ts` (actions
  `rules.run-menu` / `rules.run`: replaces the open context menu in place through `menuStoreFor().show` with the
  saved rules), `RunToast.tsx` (an effect wearing the `mail-actions.toast` parts with `data-source="rules"`),
  `Issues.tsx` (the rules window's problems), `skin.ts` `RULES_SKIN_CSS` (registered in `theme/compile.ts`). The
  layout's `rules.run-menu` action sits in the row and folder menus. Core: `render_rule` writes no `id=""` for a new
  rule, so its text form reads back. e2e helper `e2e/support/rules.ts`.
- One compact problem indicator (ADR 0221): `ui/src/widgets/ProblemIndicator.tsx` (parts `problem*`, skin `PROBLEM`
  in `theme/skin.ts`): toggle mode (button + native popover; the rules window) and follow mode (the host opens the
  details; the search field).
- Live search (ADR 0220): `ui/src/features/search/liveSearch.ts` (`useLiveSearch` / `planLiveSearch`: commit on the
  settled pause or Enter, `CheckQuery` before searching, stale checks dropped); `SearchForm` shows the query mistake as
  the `ProblemIndicator` in follow mode (details = `search-bar.error`, the field's `aria-describedby`); `useSearch`
  keeps the previous results of the same scope (`keepsSearchResults`); one check definition (`checkQuery` /
  `useCheckQuery`, `state/queries.ts`).

### R2

- Contract (ADR 0222): core `RuleFromText { draft }` (`nail_config::rules::parse_rule_draft`, `read::Mode::Draft`:
  empty names and values are reported, the rule kept), `RuleRun.target` (`RuleRunTarget`; store `rule_runs.target`,
  schema v21 `nail_store::rules::V21`), `DeleteRule` deletes the rule's runs (`Store::delete_rule_runs`),
  `GetMessageFacts` and `SuggestValues` in `crates/nail-core/src/values.rs` (`facts_of`, `rank`; store
  `values.rs` `suggest_tags` / `recent_blob_hashes`; `nail_rules::parse_list_id`). UI: shared pickers
  `ui/src/widgets/pickers/` (`Picker`, `PICKER_KINDS`, sources, texts `pickers.ftl`), values from the mail
  `ui/src/features/rules/fromMessage/` (`useMessageFacts`, `valuesForCondition`, `ValuesFromMessage`; the rules
  store's `origin`; texts `rules-from-message.ftl`), dynamic menu sources `ui/src/features/menus/sources.ts`
  (`Feature.menuSources`, `AppRegistry.menuSources`), mock `ui/src/api/mockValues.ts`; theme regions `rules.header*`,
  `rules.segmented*`, `rules.form*`, `rules.lower*`, `rules.footer*`, `rules.empty`, `picker*`.
- WR6 R1 leftovers (ADR 0226): `features/menus/ContextMenu.tsx` shows a menu source as a hover / arrow-key
  submenu (`MenuSourceLoader`, sources loaded when the list appears, `submenuPlace` keeps popups inside the window);
  the app shell provides `AppRegistry.menuSources` as `MenuSourcesContext` (`App.tsx` `FeatureEffects`);
  `literalMenuLabel` / `menuLabelText` (backslash mark); "Run rule" = `runMenuSource` in `features/rules/runMenu.ts`.
  The search field is a combobox with a floating hints listbox (`widgets/SearchBar.tsx`: `hintsWhileTyping`,
  `nextHint`; skin `search-bar.hints`); a folder change searches the typed text in the picked folder
  (`features/search/liveSearch.ts` `commitScope`). The mock's `RunRules` answers finished runs.
- Rules window redesign (ADR 0223): `features/rules/` `RuleEditor.tsx` (header with name, On and the shared
  `Segmented` Editor / Text; questions; unsaved-changes guard), `RuleForm.tsx` (WHEN / WHERE / IF / THEN rows),
  `ConditionEditor.tsx` / `ActionEditor.tsx` (rows with `PickerField.tsx`, a thin adapter over
  `widgets/pickers` `PickerField`, and `AddMenu.tsx`, the shared `features/pim/PimMenu` with `showLabel`),
  `TextView.tsx` + `kdlTokens.ts` (highlighted copy under a transparent textarea, line numbers), `LowerPanel.tsx`
  (Preview / Recent runs), `Footer.tsx` (problem badge `Issues.tsx`, status, Delete…, Run on, Run / Test / Save),
  `Confirm.tsx` (alertdialog over inert content), `runOn.ts` (Run on choices and default), `describe.ts` (actions,
  run targets, why a run cannot be undone), `starters.ts` (empty-state templates), `closeGuard.ts` (a closing window
  with unsaved changes is put back and asks; registered in `effects`), `skin.ts` (container query, stacked below
  `RULES_STACKED` = 760 px). `RunPanel.tsx` is gone; the store has `dirty` / `pending` / `guard` and no `picked`.
  Window `rules` is 1100x760 in `defaults/layout.kdl`.
- Shared pickers (ADR 0224): one `Picker` (combobox with a listbox, or a tree for folders) in the virtual account
  editor, synchronization policies, notification overrides, an identity's reply-to, the vacation sender and every
  rules editor field; `foldersQueryOptions` (`state/queries.ts`) is the one `ListFolders` query of `useFolders` and the
  pickers; `picker.input` shares the form inputs' look (`theme/skin.ts` `INPUTS`). The search field's values
  (`useSearchValues` / `SearchValues`) open in the hints popup after `from:`, `to:`, `cc:`, `tag:`, `account:`,
  `folder:`.
- Values from the mail (ADR 0225): `features/rules/fromMessage/` `facts.ts` (`valuesForCondition`,
  `valuesForAction`, `applyToCondition`, `applyToAction`: the picked value with its comparison and address field),
  `ValuesFromMessage.tsx` (`ValuesFromMessage` beside each condition, `ActionValuesFromMessage` beside move / copy
  folders and tag / untag), `entryPoints.ts` ("Add to rule…" = `rules.add-to-rule` with a menu source of the saved
  rules; `selectedOrigin`, also used by `rules.create-from-message`). Registered in `features/rules/index.ts`.
- Shared helpers from the integration: `state/mailOps.ts` `cachedFolder` (rules lower panel, `mail-actions`
  `folderRole`), `e2e/support/rules.ts` (Work inbox, rules window, footer, toast helpers).

### R3

- Contract (ADR 0227): `SuggestAddresses` with an empty prefix answers the most-used correspondents
  (`nail-core` `composer.rs` → `Store::most_used_recipients` in `crates/nail-store/src/pim/contacts.rs`: collected
  addresses by `usage_score`, the user's own addresses (`Service::own_addresses`) left out, contact names for
  contacts in autocomplete books; `CANDIDATE_ROWS` shared with `suggest_recipients`). Mock: `features/composer/mock.ts`
  `suggest`.
- WR7 (ADR 0229): the rule list is a multi-select listbox over `widgets/listSelection.ts` (also used by
  `features/pim/ContactList.tsx`); `RuleManager.tsx` `selectedRules` / `selectionForKey`; Run sends one `RunRules`
  with the selected ids in file order, Test one `TestRule` per rule (Preview grouped by rule). Run on lives in the
  rules store (`runOn`, reset by `setOrigin`). The combined Exchange badge in `features/exchange/Rules.tsx` sums the
  reasons of every Exchange account through a renderless per-account probe on `useExchangeRules`; its lines are the
  row's description. Row controls (drag handle, On mark) are pointer-only. Helpers: `e2e/support/rules.ts`
  `ruleInList` / `rulesList`.
- WR8 (ADR 0228): the shared `Picker` gained a multi-value mode (chips, `picker.chips` / `picker.chip*`, list-style
  in `theme/compile.ts`), `strict` and `accounts`; converted fields: junk, server rules, vacation, Also my addresses,
  search index, MCP grants (accounts + hidden folders), export, import target, key lookup, Exchange automatic
  replies. Playwright helpers `e2e/support/pickers.ts`.
- WR9: built-in theme Paper (`defaults/themes/paper.kdl`, Nail's existing tokens only;
  registered in `nail-config` `themes.rs` and `nail_api::appearance::BUILTIN_THEMES`); theme counts in tests derive
  from `BUILTIN_THEMES`. A user theme may not use a built-in id, so the config tests' user theme is `parchment`.

### R4

- Contract (ADR 0230): the queue summary of message writes. `nail_api::ops` `OpsSummary` / `OpsAccountSummary` /
  `OpFailure` (`from_accounts`, `retain_accounts`, `waiting`); requests `GetOpsSummary`, `RetryFailedOps`,
  `DismissFailedOps`; events `OpsChanged` and `Resync`. Store `queue.rs` `write_queue_counts` (contract name
  `op_queue_counts`), `newest_failed_op`,
  `retry_failed_ops`, `dismiss_failed_ops` and the `Replayer::group_recorded` hook. Core `ops_summary.rs`
  (`Service::ops_summary`, `broadcast_ops_changed` / `ops_changed_throttled` under `Inner::ops_events`,
  `OPS_CHANGED_INTERVAL`), sent from `mail.rs` `announce_enqueued` / `retry_op`, `replay.rs` (per group and at the end
  of `replay_account`); `Service::resync_events` ends with `OpsChanged` and `Resync`. Mock queue:
  `ui/src/api/mockOps.ts` (`MockData.opQueue`). Status bar texts of the summary: `locales/*/status.ftl`.
- WS1 (ADR 0231): message writes send no `OpStatus` (queued, retried or replayed; folder changes keep it). Schema
  v22 adds `op_queue.error_code` / `error_localized`; `ReplayOutcome::Retry` / `Fail` carry `nail_store::OpError
  { code, localized, message }` (`From<String>` = class `internal`), so `OpFailure` names the real reason after a
  restart. `Store::write_queue_counts` also counts `folder_ops`, `gmail_label_ops` and `exchange_ops` (since V1 their
  failures too, ADR 0287). A deferred pass logs one INFO line ("writes
  deferred; retrying later"; the text at DEBUG). It then schedules a quick retry (ADR 0245, `replay_retry.rs`
  `ReplayRetries` under `Inner::replay_retries`: `RetryPolicy` waits from `EngineTiming::replay_retry` up to a minute,
  five times, or the server's `Retry-After`; reset by a pass that defers nothing). `ingest::resolve_id` skips a server message while a move or delete
  of the same Message-ID out of that folder waits or failed (`Store::held_move_outs`, read once per batch) and lists
  its UID in `sync_refetch` (`Store::record_refetch`; `sync.rs` `retry_skipped` fetches `refetch_uids` once no write
  holds them back, ADR 0233): no duplicate rows after a UIDVALIDITY reset, and no copy lost. Test helpers `nail_core::testing::store_op_id` / `wire_op_id`. The lag tests: `app/src-tauri`
  `a_lagging_forwarder_resyncs_the_webview`, `nail-server` `a_lagging_client_is_resynced`.
- WS2 (ADR 0232): `ui/src/state/opsSummary.ts` tracks the summary (`opsWaiting` pinned by the `ops` ts-vectors);
  `uiStore` `opsSummary` / `setOpsSummary` / `resyncAt` / `resynced` (no `failedOp` / `opFinished`; `pendingOps` =
  ids queued since the last summary). `App.tsx` on `Resync` refetches folders, lists, conversations, searches and
  `queryKeys.allMessageBodies`; `MessageList` prunes a stale selection (`refetchedSince` in
  `actions/mailTargets.ts`). E2e `r4-status-bulk.spec.ts` (300-message move; dropped events via
  `page.routeWebSocket`).
- WS3 (ADR 0232): `widgets/FolderPicker.tsx` is a combobox / listbox (`matchRank`, `filterFolders` uses it;
  `sourceFolderOf` and `ASKS_BEFORE_MOVE` in `features/mail-actions/move.ts`; part `folder-picker.notice`); the
  confirmation is a `ConfirmDialog` in the window (R6). `isDraftMessage` = the `\Draft` flag; `isMisplacedInDrafts`
  and action `mail.move-out-of-drafts` (`{role: "inbox"}`, in `layout.kdl`'s reader toolbar and menus). Core
  `draft_edit.rs`: `EditDraftMessage` on a non-`\Draft` message makes a draft without a server copy (the mock
  `mockDrafts.ts` likewise). E2e `r4-move-picker.spec.ts`.
- Review fixes (ADR 0233): a draft's server copy is removed only when it is Nail's own copy or flagged `\Draft`
  (`composer.rs` `draft_copy_removal_in`); `DismissFailedOps` puts dismissed moves / deletes back
  (`queue.rs` `revert_move_out`, `DismissedOps`). Shared UI pieces: the mail confirmations (since R6 the shared
  `ConfirmDialog`, focus back to the same button after a failure), `FolderRowLabel`, `listOptionId` (`rovingFocus.ts`), `errorReason`
  (`api/client.ts`), `messageTarget` / `runOptionsOf`. E2e `r4-status-failures.spec.ts` (Retry and Dismiss with the
  mock's `imap-deny`).

### R5

- Contract (ADR 0235): select all and large mail actions. `nail_api::mail_actions` `MessageTarget::List` /
  `ListTarget { list, except, as_of }` / `MailList` (`conversations`, `messages`, `search`; `folder_id`),
  `explicit_target_count`, `has_list`, `has_nested_list`, `MAX_MAIL_ACTION_TARGETS` = `MAX_REQUEST_BYTES` /
  `MAIL_TARGET_BYTES` (rows named one by one), `MAIL_ACTION_PART_MESSAGES` (was `MAX_MAIL_ACTION_MESSAGES`),
  `MailTargetResolution::{messages, as_of}`, issue `nested-list` (`too-many-messages` removed).
  `nail_api::MAX_REQUEST_BYTES` is the single definition of the largest request frame (`nail-server` `ws.rs`
  `MAX_FRAME`). Core `mail_lists.rs` (`Service::mail_list_rows`, `within`) and `mail_actions.rs` `resolve_row`;
  `remote_access.rs` checks a list's folder and exceptions. Mock: `mockMailActions.ts` (`explicitTargetCount`,
  `listRows`, `as_of` marks); `listFolderOf` in `actions/mailTargets.ts`; both pinned by the `mail-actions`
  ts-vectors. Locale slot `locales/*/list-selection.ftl`.
- WT1 (ADR 0236): list targets resolve in bulk (`ROWS_PER_STORE_CALL` = 500 rows per store call in
  `mail_actions.rs`; message rows through `Store::target_messages`, `TargetMessage::row` = the rowid); `plan_moves`
  looks up the target folder once per account. The `as_of` mark is `mark-<n>` from `Store::message_mark` (the
  `message_listed_seq` counter, the latest `messages.listed_seq`, ADR 0238); `ApplyMailAction` leaves out a list's
  messages above it, any other mark format is an invalid request. Actions above `MAIL_ACTION_PART_MESSAGES` run in parts, each its own store transaction
  (`Store::apply_mail_batch_part`; a later part joins the first part's batch through `into`) with one
  `MailChanged` and one `OpsChanged`; undo in parts (`undo_mail_batch_part` / `undo_mail_batch_rest`). The store
  keeps 64 prepared statements per connection (`STATEMENT_CACHE` in `store.rs`). MCP takes no list targets.
- Review (ADR 0238): one row rule `MailList::row_target` (`listed_folder_id` of a chip list) = UI
  `actions/rowTargets.ts` (`rowTarget`, `rowFolderOf`, `listRowTarget`; also used by the mock), pinned by the
  `mail-actions` ts-vectors; `mail_list_rows` reads a list in one store read (`Service::local_hits` for a search);
  list rows and exceptions skip vanished messages (`Gone::Skip`); `apply_resolved` / `apply_part` re-check each
  part and report `MailActionResult::left_out`; the mark is `listed_seq` (schema v24). UI: live region
  `message-list.announcer` beside the list box (visually hidden in `theme/skin.ts`), `list.toggle-row`
  (`ctrl+space`, through `widgets/messageListControl.ts`), Shift + arrows under select all.
- Verification fixes: `resolve_targets` counts distinct conversations (`conversation_of`; two search hits of one
  conversation count once, as in `mockMailActions.ts`); `useListCount` (`state/queries.ts`) keeps a previous count
  only for the same list, and "All selected" (`message-list-all-selected-counting`) stands in while the current
  list is counted.
- WT2 (ADR 0237): `list.select-all` (default `ctrl+a` / `meta+a` in the list, the palette, the row menu) and
  `list.clear-selection` (`escape`) in `features/mail-actions/index.ts`; the list selection's `all: { list, except }`
  and `mailListOf` / `withAsOf` / `inAll` / `toggleExcept` in `actions/mailTargets.ts` (`currentTargets` returns
  one list target); "All N selected" = part `message-list.selection-summary` (sticky; count from
  `useListCount`). Every action on a whole list asks once (`features/mail-actions/bulk.ts`, `BulkConfirm.tsx`,
  modal `mail-bulk-confirm`), unless its own question already counted it (the Move window's Drafts / Trash / Junk
  question and "Delete permanently?", both counting `MailTargetResolution::messages`); `applyInChunks` is gone,
  `RunOptions.resolution` / `confirmedTargets` send the counted ids or the list with its mark. E2e
  `r5-select-all.spec.ts`; numbered bulk mail on the IMAP mock for R4 / R5 specs: `e2e/support/bulkMail.ts`.

### R6

- Contract (ADR 0239): one dialog pattern. `ui/src/widgets/dialog/`: `DialogFooter` (roles `primary` /
  `secondary` / `cancel` / `start` / `done`; `footerOrder(os)`: Windows / Linux primary first, macOS mirrored; the
  viewer's system from the browser, `viewerOs`; `DialogOsContext` pins one), `ConfirmDialog` (`risk`: a destructive
  verb is red, never focused, never on Enter; a normal one is focused and runs on Enter), `DialogForm`
  (Ctrl+Enter in a text area), `UnsavedPrompt`, `SettingsSaveBar` + `settingsDrafts.ts`. The close guard
  `ui/src/layout/closeGuard.ts`: guarded windows that leave `UiState.windows` while dirty come back and the prompt
  window `unsaved-changes:<window id with _ for :>` opens over them (`modalOwner`); `askToLeave` for moving on
  inside a window; the settings page registers a guard and shows the save bar (`features/settings/widgets.tsx`,
  the page's guard key in the settings store for `settings.section`). Parts `dialog.*` and `settings-save-bar`
  (`DIALOG_SKIN_CSS`; `dialog.footer` in `DIALOG_BUTTON_ROWS`; one rule set in `defaults/theme.kdl`). Texts
  `locales/*/dialog.ftl`. Reference migrations: `widgets/DeletePermanently.tsx`, `features/appearance/ThemeDialogs.tsx`.
  E2e `r6-dialog-pattern.spec.ts`; helpers `emulateViewerOs` / `expectDialogFooter` in `e2e/support/windowTour.ts`.
- WD2 (ADR 0241): rules — `features/rules/RulesGuard.tsx` (the editor's close guard in a window, a settings draft
  on the settings page; `askToLeave` through the store's `leave`), `Questions.tsx` (modal `rule-delete` /
  `rule-run`), `windows.ts`; the footer is `DialogFooter` inside `rules.footer`. Appearance is one settings draft
  (`AppearanceSettings.tsx`); the toolbar / column editors are settings drafts (`customization/Editors.tsx`); the
  merge wizard uses `DialogFooter`. PIM: `features/pim/Confirm.tsx` (`askPim`, the modal `pim-delete-event` /
  `-task` / `-group`, `pim-remove-source`), `useEditorGuard` and `EditorLoadError` in `pim/common.tsx`; scheduling's
  Cancel meeting is a `ConfirmDialog`. E2e `r6-wd2-dialogs.spec.ts`; `e2e/support/appearance.ts`.
- WD3 settings and accounts (ADR 0242): every settings widget keeps its edits in `useSettingsForm`
  (`ui/src/features/settings/draft.ts`: value / set / dirty / discard / revision over the saved value, registered with
  `useSettingsDraft`; `useLeaveDrafts` asks before another item inside a section; `useSettingsGuard` is the page's
  close guard). Questions of the sections: `askSettingsQuestion` + `SettingsConfirmDialog`
  (`features/settings/confirm.tsx`), one confirmation window kind per question (`remove-account`,
  `delete-virtual-account`, `reset-junk-filter`, `revoke-mcp-client`, `switch-vault-encryption`, `delete-key`,
  `remote-confirm` for `features/remote/fields.tsx` `ConfirmButton`). `widgets/AccountSetup.tsx`: `DialogFooter` on
  every step, Done on the result, `useCloseGuard` once something was typed. `features/sync/Sync.tsx`: the settings
  form is a draft, the `sync-folder` dialog a `DialogForm` with Save / Cancel and a guard. Vitest host
  `features/settings/testing.tsx` (`renderSettings`, `saveSettings`, `confirmSettingsQuestion`); e2e
  `e2e/support/settings.ts` (`saveSettings`, `answerQuestion`) and `r6-wd3-settings.spec.ts`.
- WD1 mail (ADR 0240): the composer registers the close guard (`ComposerCloseGuard`; `sessions.ts` keeps an
  unsaved composer's state, `catchUp`), Discard is a destructive `ConfirmDialog`; folders, Gmail labels and Exchange
  categories / mailboxes use `DialogForm` / `DialogFooter` with a guard and destructive deletes;
  `widgets/DialogStates.tsx` holds `EmptyDialog` (one Done), `useCloseNow`, `useTagDialog`, `useTagDialogGuard`,
  `TagDialogFooter`; the print dialog (Print, Save as PDF…, Cancel), Snooze, the send veto and the move question use
  the shared pieces. E2e `r6-wd1-mail-dialogs.spec.ts`; `workFolderRow` / `folderMenuItem` in `e2e/support/views.ts`.
- WD4 data, security, plug-ins (ADR 0243): the portability, diagnostics, recovery-key, pairing and plug-in install
  wizards end in `DialogFooter` (Cancel on every step, Done on the result); destructive confirmation windows
  `plugin-uninstall`, `security-recovery-remove`, `connection-log-clear`; `PluginDialogs.tsx` maps a plug-in's
  buttons to roles (its `primary` the primary, the first other one secondary, Nail's Cancel answers `null`, a button
  `cancel` takes its place). E2e `r6-wd4-data-security-plugins.spec.ts`.
- R6 integration: `FooterButton` `ariaDisabled` / `describedBy`; `features/agents/PolicyEditor.tsx` is a settings
  draft (`useSettingsForm`, one `SetActionPolicy` per changed kind on Save). The a11y window sweep
  (`e2e/tests/a11y-windows.spec.ts`) reports Windows, Linux and macOS in its three modes and checks each window with
  `expectDialogPattern` (`e2e/support/windowTour.ts`: ×, no focused destructive button, the footer order, the
  roles and focus in `TOUR_FOOTERS`) and closes it with Esc; `openMailAs` / `unsavedPrompt` there serve the R6 specs.
- R6 review (ADR 0244): `MailConfirm` removed; questions go through `askQuestion` / `QuestionWindow`
  (`widgets/dialog/QuestionWindow.tsx`; `askSettingsQuestion` and `askPim` are that) or, for windows with their own
  content, `pendingSlot` / `askInWindow` / `usePendingQuestion` (`widgets/dialog/pending.ts`). Contacts delete
  through `features/pim/contactDelete.ts` (`pim-delete-contacts`). The key-binding editor keeps
  `KeyBindingChange`s (`previewKeyBindings` in `features/customization/editorModel.ts`) until Save; the plug-in
  manager, its window (save bar + settings guard) and the Exchange inbox-rule switches are settings drafts
  (`exchange-server-rule-delete` asks). `popOutWindow` / the pop-out page's return await `mayMoveWindow` →
  `confirmLeave` (`layout/closeGuard.ts`) unless the preparer was registered with `handsOverChanges` (the composer).
  `SettingsSaveBar` has a polite `settings-save-bar.status` and `focusAfter`. E2e `r6-review-dialogs.spec.ts`.

### R7

- Contract (ADR 0246): `nail_api::pim::calendar_view` holds the calendar palette (`CalendarColor`,
  `calendar_palette`, `next_calendar_color`), `CalendarPreferences` / `WorkHours` and the quick-create result
  (`ParsedEventText`, `ParsedSpan`, `ParsedPart`); `EventInstance.my_status` is the user's `PARTSTAT`. The core
  answers `GetCalendarPreferences` / `SetCalendarPreferences` (app-settings key `calendar-preferences`,
  `crates/nail-core/src/pim/calendar_view.rs`, checked on restore in `portability/backup.rs`), `ListTasksDue`
  (`pim/events.rs` `tasks_due`) and `ParseEventText` (`nail-event-text`). `nail_api::testing::busy_instance` is the
  shared `EventInstance` of tests; `crates/nail-core/tests/common` has `error`. The UI derives `CALENDAR_COLORS`
  from the generated `CALENDAR_PALETTE`; the mock's user addresses are `userAddresses` (`api/mockAccounts.ts`).
- Quick look and editor (ADR 0248): `EventPopover.tsx` fills the quick look (facts, people, Join, Edit /
  Delete / Send update, the answer for an invitation; `occurrenceFields`); `eventLook.ts` holds its pure helpers
  (lengths as text, the reminder chip's choices, people summaries, call links, overlaps). The compact
  `EventEditor.tsx` uses `RepeatSelect` / `RecurrenceDetails` (`RecurrenceEditor.tsx`), `ReminderChip` and
  `DateTimeInput`'s `display="text"`. `scheduling/Answer.tsx` `AnswerSegments` is the one answer control (card,
  meeting panel, quick look); the card's day strip uses `model.ts` `stripWindow` / `hoursOf`; the reader leaves out
  the iCalendar part through `shownByInvitationCard` and `useInvitationCard` (`widgets/AttachmentList.tsx`). The
  free/busy lanes (`FreeBusyTimeline.tsx` `Lanes`) have the movable meeting frame (`FRAME_STEP_MINUTES`). Styles:
  `lookStyle.ts` (`pim.look.hidden` is the visually hidden label). Tests: `pim/lookTesting.ts` `chooseFromMenu`;
  e2e `support/invitations.ts` (iMIP mails), `support/eventEditor.ts` (`startNewEvent`), `r7-p2-look.spec.ts`.
- Time grid (ADR 0247): `time.ts` `placeDay` cascades overlaps (`dragRange`, `clickRange`, `snapDown`, `minuteAt`,
  `visibleInstances` — the one rule for hiding declined occurrences, used by every view); `NewEventDraft.tsx` asks
  for a drawn event's title in the shared `Popover`; `EventItem.tsx` opens the quick look on a click
  (`setQuickLook` with `anchorOf`) and the editor on a double-click (`useOpenInstance`); `TimeGrid` opens at the
  working day's start unless the widget sets `scroll-to`. Styles: `gridStyle.ts`; e2e `r7-p1-grid.spec.ts`.
- Views and shell (ADR 0249): `viewsModel.ts` (narrow fallback to three days, then one, below about 90 px a
  column; agenda days, month lanes, year heat, free-time blocks, search groups, quick-add chips, mini-month band
  and dots), `viewHooks.ts` (`useCalendarZones`, `useElementWidth`, `useLayoutShowsSidebar`, `useCoarsePointer`).
  The calendar window has two breakpoints in `defaults/layout.kdl` (from 900 px with the sidebar, below without);
  without a sidebar the calendar offers a "Show calendars" drawer and a floating New event. `PimState.shown` is the
  view on screen (calendar.next / .previous page by it, the mini-month draws its band). The week start preference
  reaches `viewRange` (`ViewOptions.weekStart`), `monthGrid`, `dayGridMove` and `MonthGrid` (`weekStart`).
  Quick add passes a parsed repetition to the editor through `EventEditorTarget` `new.recurrence`. Styles:
  `viewsStyle.ts`; strings `calendar-views.ftl`; e2e `r7-p3-views.spec.ts`.
- Core (ADR 0250): `nail-event-text` reads English text (`keywords.rs`, `scan.rs`). `my_status` comes from
  `EventFields::my_status` when instances are read (`Store::list_event_instances_for` with the user's addresses,
  `Service::me`); `nail_dav::own_busy_periods` reads it from the instance. Default colours: `Store::save_calendar`
  gives a new calendar without a colour `next_calendar_color` over the stored colours; schema v25's backfill
  (`pim::collections::backfill_calendar_colors`) colours existing calendars once; Graph's `hexColor` arrives as
  `ExchangePimFolder::hex_color` (`exchange/pim.rs` `server_color`). MCP: `find_free_time` `working_hours` (the
  preferences' working hours and days), `list_tasks` `due_after` / `tz` (`ListTasksDue`).
- Review fixes: `ListEventOverlaps` (`pim/events.rs` `event_overlaps`) answers the quick look's "Overlaps …" with
  `nail_itip::conflicts::find_conflicts`, the invitation card's rule (cancelled, free and declined occurrences do
  not count); `SearchPim` hits of a series carry the next occurrence (`pim/search.rs` `nearest_start`);
  `ParseEventText` without `now` uses the core's clock. UI: `time.ts` `sideBySideMinutes` (cascade only when a
  title line of the earlier card stays visible, from the grid's measured scale), `Popover` re-places itself on
  resize (`ResizeObserver`), `DueTaskItem.tsx` (all-day row and "Due this week": checkbox, drag, Plan at
  `PimState.planSlot`), `newEvent.ts` `writableTaskLists`, `prefs.ts` `workHourRange` / `workHoursValid` (pinned by
  `ts-vectors/calendar.json`), `eventLook.ts` `lengthText` is the one length wording, `peopleSummary` the one
  people summary, `EventPopover.tsx` `focusAfterDelete`. e2e `r7-p3-tasks.spec.ts`.

### R8

- Contract (ADR 0251): `nail_api::pim::calendar_view::FreeTimeHours` is `FindFreeTime.hours`; the core cuts free
  stretches to one day's hours on the chosen days (`crates/nail-core/src/pim/free_time.rs` `within_hours`, the
  working day from the calendar preferences), and the MCP tool `find_free_time` builds `hours` from
  `working_hours` / `day_start` / `day_end` (`crates/nail-mcp/src/pim.rs` `free_time_hours`). `RunRules.list` is
  the R5 `ListTarget` (refused by the core until the core package); `UpsertTaskArgs.reminders` /
  `TaskReminderArg::to_alarm` and `CreateEventFromTextArgs` (`nail_api::mcp::tools`) are the shapes of task
  reminders and of `create_event_from_text`. UI mock: `pim/mockCalendarView.ts` `freeTimeWindows`,
  `api/mockMailActions.ts` `listTargetMessageIds` (the rules mock's list runs). Texts: `status-retry-failed` /
  `status-dismiss-failed` (`app.ftl`), slot `pim-actions.ftl`.
- Calendar and PIM UI (ADR 0252): `pim/colors.ts` `displayColors` / `colorDistance` (OKLab,
  `MIN_COLOR_DISTANCE`; `colorOf` shows the result), the seed colour `nail_testkit_net::SEED_PERSONAL_COLOR`;
  `pim/PimMenu.tsx` (`PimMenu` and `usePimContextMenu`, the right-click menus, adapt PIM entries to
  `menus/ContextMenu.tsx` local items and `menus/MenuButton.tsx` `useMenuButton`; a portaled menu goes into the
  `data-part="app"` root;
  `EventItem.tsx` `useEventMenu`); `pim/QuickAdd.tsx` `EventFromTextDialog` (window `pim-event-from-text`, action
  `calendar.new-event-from-text` in `pim/index.ts` `actionInfo`); `pim/ReplyToast.tsx` (undo for invitation
  answers, `offerReplyUndo` from `scheduling/queries.ts`), `pim/TextToast.tsx`; `pim/common.tsx` `SyncState` (the
  conflict choice of contacts and events); `pim/queries.ts` `useRecentMail` (own key `pimKeys.recentMail`: the mail
  lists treat every `search` entry as theirs); `TimeGrid.tsx` `TOUCH_HOLD_MS` / `TOUCH_SLOP` (touch drawing).
- Mail and windows UI (ADR 0253): favorites name the window they open (`widgets/folderPaneState.ts`
  `FAVORITE_TARGETS`, `favoriteWindowView`; `FAVORITE_SEARCH_EXCLUDES`); the folder tree marks a searched folder
  (`folder-tree.item[data-state~="searched"]`); the close guard asks once about several windows
  (`layout/closeGuard.ts` `SEVERAL_GUARD`, `UnsavedPrompt`'s `SeveralPrompt`); settings drafts live in a
  `DraftScope` (`widgets/dialog/settingsDrafts.ts`, `SettingsDraftScope` for a window of its own);
  `DialogFooter.secondary` takes several buttons (`order.ts` `secondaryOrder`); menu buttons share
  `features/menus/MenuButton.tsx` `useMenuButton` (`ContextMenu` `alignRight`, `owner`, `menuPosition`); the
  rail's account menu (`features/shell/accountMenu.ts`); the composer preview is a frame document
  (`theme/reader.ts` `framedDocument`, `widgets/MailFrame.tsx` `useLocalFrame`); each composer keeps its
  sign / encrypt report (`features/security/composerStore.ts` `setReportOf` / `activate`); list runs of rules
  (`features/rules/runTargets.ts` `wholeListOf`); the toolbar customizer's groups
  (`features/toolbar-editor/ToolbarCustomizer.tsx` `AVAILABLE_GROUPS`).
- Core (ADR 0254): list runs `rules.rs` `run_rules_on_list` over `mail_actions.rs` `list_target_messages` (the
  shared `resolve_list` of mail actions); every rule run evaluates in parts of `RUN_PART_MESSAGES`. Task
  reminders: `crates/nail-mcp/src/writes/pim.rs` `task_alarms` (plug-ins: `nail-plugins` `writes.rs`
  `ReminderIn`); `create_event_from_text`: `writes/pim.rs` with `McpData::local_zone`, `dry_run` in
  `writes/mod.rs` `dry_run_preview`. Time-zone changes: `pim/zone_watch.rs` (Windows registry watcher; the
  helpers in `crates/nail-core/src/registry_watch.rs`, shared with `appearance.rs`). Feed moves and intervals:
  `pim/feed_http.rs` `moved_to`, settings `pim.feed-refresh.<source>`; Sieve status: setting
  `sieve.uploaded.<account>`. `Recurrence.periods` (`nail-ical` read / write / expand / edit). Server hits:
  `nail_search::imap::may_match`. Unified lists: `thread/activity.rs` `SENT_JOIN_PAGE_SQL`. Schema v26
  (`junk_verdicts.unsure`).
- Stable tests (ADR 0255): `nail-server` `ws.rs` sends answers through the event task, after the events queued before them
  (`Forward`); a forced Sieve upload is `SieveCtl::force` / `take_forced` (`crates/nail-core/src/sieve.rs`), kept
  apart from the uploads in progress; `exchange/sync.rs` `apply_hierarchy` writes another mailbox's folders only
  while that mailbox is configured (checked in the same store call); `useLayoutEdit` refreshes the layout history
  after each write (`refreshEditHistory` / `cachedRevision`, `ui/src/state/editHistory.ts`); a `SetUiState` answer
  sets only its own key, and only from the newest write of it (`useSetUiState`); `nail-bench` `close`
  waits for the search index's writer lock and the store's write-ahead log to go. Tests: `replay` tests capture logs through a process-wide recorder
  (`capture_on_this_thread`), `nail-core` tests wait on progress with `eventually_progressing`; e2e
  `r8-p4-rule-drag.spec.ts`, `r8-p4-dialogs.spec.ts`, Exchange helpers in `e2e/support/exchange.ts`.
- Integration: state kept per UI store is a `UiStoreMap` (`ui/src/state/uiStore.ts`; keyed by the app store
  behind a view, `rootUiStore`), and `scopedUiStore` registers a reader card's view (`registerUiStoreView`), so a
  card's widgets share the app's feature stores, open questions and guards. Pop-out key bindings in
  `defaults/layout.kdl` (`window` context); `MAX_TASK_REMINDERS` and `JUNK_DEFAULT_HAM_CUTOFF` in
  `ts_constants.rs`; the plug-in SDK's `PluginTaskReminder` (`packages/plugin-api/src/api.ts`, checked by the test
  host). `UiStateChanged` goes through `applyUiStateEvent` (`ui/src/state/uiState.ts`), which leaves a key alone
  while this client's write of it is on its way; the newest write's answer sets it.

### R9

- Contract (ADR 0259): `nail_api::undo` (`UndoHandle`, `ChangeUndo` on `McpAuditEntry.undo`, `NotUndoableReason`,
  `PimUndo` on `EventSaved` / `ContactSaved` / `TaskSaved` / `PimDeleted`, `UndoPimChange` with
  `PimUndoResult` / `PimUndoQuestion` / `PimUndoIssue`, `PIM_UNDO_SECS` = `MAIL_UNDO_SECS`, `AgentMailChange` for
  `Event::AgentChangedMail`); `nail_api::about` (`GetAbout` → `AboutFacts`, `BuildInfo`, `BuildChannel`). The
  audit's undo: `nail-mcp` `writes/plan.rs` `Executed::note_undo` → `McpWriteResult::Done.undo` (never
  serialized) → `writes/mod.rs` `audit_undo` → `McpAuditRecord.undo` (`nail_store::AuditUndo`, column
  `mcp_audit.undo`, schema v27); `Store::mcp_audit_page` (`McpAuditQuery`: client, plug-in, page) shows each
  state from `mail_batches` / `pim_changes` (`crates/nail-store/src/undo.rs`). `pim_changes` (schema v28,
  `crates/nail-store/src/pim/changes.rs`, ids `change-<n>`). About: `nail-core` `desktop.rs` `about_facts`
  (remote sessions without folders, `remote_access.rs`), `crates/nail-build-info`. UI: slot `features/undo/`,
  texts `undo.ftl` / `core-undo.ftl`; mocks `system/mock.ts` `aboutFactsOf`, `pim/mock.ts` `UndoPimChange`,
  `mcp/mock.ts` (`plugin_id`).
- Integration: agent and plug-in mail writes are `nail_mcp::MailStep`s joined into one batch by
  `Service::apply_mail_steps` (`mail_actions.rs`; a step with nothing to do is left out, a later failing step leaves the
  earlier ones applied and counts the rest in `left_out`); permanent delete stays `DeleteMessages` without undo.
  Calendar, contact and task writes are recorded per request in `nail-core` `pim/undo.rs` (`pim_changes`,
  `pim_change_parts.before` sealed at rest, `pim_quiet_ops` for quiet undos; a later request of the same agent or
  plug-in call joins the change its first one recorded, `joins`); `McpCore::handle_write` and `dispatch_remote` send them through
  `pim::handle_as` with the agent's, plug-in's or session's actor. The tool descriptions append `pim_undo_note!()`
  (`crates/nail-mcp/src/tools.rs`). UI (ADR 0262): every undo goes through `features/undo/run.ts` `undoChange`
  (refusals are results); `mcp/AuditUndo.tsx` (the log's Undo column, also the plug-in view's Changes);
  `undo/Notice.tsx` (the mail window's agent notice, the shared `Toast`), `undo/Question.tsx` (`undo-pim-question`);
  `pim/undoNotice.ts` (`pimWrite` offers Undo when a save names a change); mocks `pim/mockChanges.ts`,
  `mcp/mock.ts` `simulateAgentWrite`. About and rail (ADR 0263): `nail-core` `desktop/about.rs` (OS and component
  facts), `features/system/AboutNail.tsx` + `about.ts`, the menu `context:nav-rail.account`, tokens `rail-hover` /
  `rail-pressed` / `cursor.action` (`T.railHover`, `T.railPressed`, `T.cursorAction` in `ui/src/theme/tokens.ts`;
  every clickable skin uses `T.cursorAction`), no divider for `resizable=#false` (`LayoutRenderer`); toolbars count
  their items' margins (`widgets/Toolbar.tsx` `itemRoom`).

### R10

- Contract (ADR 0264): `Request::RunJunkFilter` → `JunkFilterRan` (`nail_api::triage::JunkRunResult`,
  `JUNK_RUN_NOT_READY`), answered by `nail-core` `junk_run.rs`; context parts `message-view.link`,
  `message-view.address`, `calendar.event`, `contacts.row`, `tasks.row`; menus' `MenuItem::Slot` / `Hide`
  (`MenuItemRef`), `ResolvedMenuEntry::Slot`, `ResolvedMenu::hidden`, the plug-in slot's limits
  (`nail_api::menus::PLUGIN_SLOT_*`); sparse menu changes `MenuChanges` (`nail-config` `menu_changes.rs`, merged in
  `LayoutFile::merge`) and the patches `CustomizeMenu` / `ResetMenu`; the mail frame's `FrameMenuReport.link`
  (`mail_frame::mailto_address`). UI: `features/menus/resolve.ts` (`expandSlots`, `menuItemRefMatches`; slots
  filled in `ContextMenuHost`), `theme/frameHeight.ts` (`FrameMenu.link` / `.address`, `mailtoAddress`),
  `ContextTarget.link` / `.address`; disabled stubs `actions/pending.ts` (`features/mail-actions/r10.ts`,
  `features/pim/r10.ts`, `features/menus/r10.ts`); mocks `api/mockMailActions.ts` (`RunJunkFilter`),
  `features/menus/mock.ts` (menu patches); texts `mail-menus.ftl`, `pim-menus.ftl`, `menus-editor.ftl`.
- Core (ADR 0265): `junk_run.rs` scores with `nail_triage::classifier::{run_skips, plan_run, is_ready}` (no
  training, no verdicts), in parts of `MAIL_ACTION_PART_MESSAGES` through `Service::resolve_targets` /
  `apply_planned` into one `junk` batch; remote sessions in `remote_access.rs`. `nail-config` `menu_changes.rs`
  `changes_for` (fewest moves: the heaviest run in default order and groups stays, `menus::menu_tokens` /
  `menu_fixed_before`) behind `CustomizeMenu` / `ResetMenu`
  (`LayoutEditor::set_menu` / `remove_named`); `LayoutFile::resolve` reports unknown actions of `hide` / `move`
  (`config-menu-action-unknown`, plug-in commands exempt).
- Mail menus (ADR 0266): `features/folders/folderActions.ts` (`folder.*`: mark all read on the folder's unread
  list, empty Trash / Junk through `askDeletePermanently`, favorites through `set-widget-option` on every
  `folder-tree`, `customization/writeBack.ts` `widgetsOfKind`) + `FolderProperties.tsx`;
  `features/mail-actions/r10.ts`, `junkRun.ts` (`junk.run*`, shown when `GetJunkStatus.ready`), `messageWindow.ts`
  (window `message`), `findRelated.ts`, `inMessage.ts` (attachment / link / address actions); the mail frame
  script reports the link under the pointer (`nail-api` `mail_frame.rs`, CSP hash in `tauri.conf.json`);
  `features/menus/targets.ts` maps attachment cards, plain-text links, header addresses and card senders to parts
  (`frameLinkTarget`, `openTargetMenu` in `store.ts`). Layout patch `LayoutPatch::SetWidgetOption`
  (`nail-config` `layout_edit::set_widget_option`; the widget's option rules apply on the re-parse).
- PIM menus (ADR 0267): `features/pim/menuSubjects.ts` (each item element registers its occurrence / contact /
  task / calendar in a `WeakMap`), `PimMenu.tsx` `usePimContextMenu` (opens the part's layout menu through
  `features/menus` `openTargetMenu` + `elementTarget`), `itemCommands.ts` (shared with the views), `r10.ts`
  (`event.*`, `contact.*`, `task.*`, `calendars.*`; `contact.export` opens the export wizard on
  `ExportSource::Contacts`, `nail-core` `portability/pim.rs` `StorePimSource::contacts`).
- Menu infrastructure (ADR 0268): `features/menus/pluginSlot.ts` (fills `slot "plugins"` from `ListPlugins`
  manifests; inline / per-plug-in submenu / one "Plug-ins" submenu; items the menu already has are left out),
  Shift+right-click `customize` in `store.ts` `OpenOptions`, the editor `MenuEditor.tsx` + `editorModel.ts` +
  `customize.ts` + `menuTitles.ts` (window `menu-editor`; every change one `customize-menu` patch through
  `state/editHistory.ts` `writeLayoutEdit`, which the layout editor and the toolbar customizer share);
  `features/plugins/placementText.ts` (the mock's `PreviewPluginPlacements`) no longer proposes menu items.

### R11

- Contract (ADR 0269): `nail_api::keywords` (`SYSTEM_KEYWORDS`, `is_system_keyword`, `user_tags`; UI port
  `ui/src/api/keywords.ts`, vectors `keywords.json`): system keywords are filtered where tags are read;
  `InstallationInfo.mapi` (`MapiClientStatus`, filled live by `app/src-tauri` `host.rs` from
  `default_apps::mapi_status` where `PlatformFeature::SimpleMapi` exists; About's row via
  `features/system/model.ts` `defaultAppStatusMessageId`); `Request::OpenKnownFolder` (`desktop::KnownFolder`,
  `DesktopHost::open_folder`), `Request::SaveAttachments` → `AttachmentsSaved` (`domain::SavedAttachment`,
  `domain::numbered_file_name`, vectors `attachments.json`), `Request::GetThirdPartyLicences` →
  `ThirdPartyLicences` (`about::ThirdPartyLicences` / `ThirdPartyPackage` / `PackageEcosystem`, from
  `ServiceOptions::third_party_licences`). Mocks: `features/system/mock.ts` (`installationOf`,
  `MOCK_THIRD_PARTY_PACKAGES`), `api/mockAttachments.ts` (`SaveAttachments`).
- Core (ADR 0270): `nail-core` `user_tags.rs` `strip_response` filters every answer of `Service::handle` /
  `handle_remote` and MCP's `search_local`; `Store::suggest_tags`, `values.rs` (`GetMessageFacts`),
  `plugin_host.rs` and `nail-mcp` `CoreData::message_summary` filter where they read; `UpdateFlags`, the `tags` mail
  action, MCP `update_messages` and rules' Tag / Untag leave system keywords alone. `desktop.rs` resolves
  `KnownFolder` (install from `InstallationInfo`, data, `<data>/logs`) for `DesktopHost::open_folder`
  (`app/src-tauri` `shell.rs` `folder_opener`, `win::open_folder`; in test runs recorded in the `opened-files` test
  control); `attachments.rs` `SaveAttachments` (reads all first, `create_new`, `safe_attachment_name`). Licences:
  `scripts/lib/licences.mjs` + `scripts/third-party-licences.mjs` (SBOM selection: `shippedNpmPackages`,
  `cargoMetadata`, `packageLock`), `build-installer.mjs` sets `NAIL_THIRD_PARTY_LICENCES`, `nail-build-info`
  `third_party_licences!()`, `nail_core::third_party_licences_from_json` → `ServiceOptions::third_party_licences`.
  MCP audit entries carry `confirmation_id` (store schema v29, `nail-mcp` `writes::audit_confirmation`).
- UI: `state/notice.ts` `useNoticeOwnership` (a notice belongs to `currentView`; the shared `Toast` and the PIM
  `TextToast` follow it; reminders, plug-in notifications and remote alerts stay app-wide); About's Open buttons
  (`features/system/AboutNail.tsx`), `ThirdPartyLicences.tsx` (window `third-party-licences`, `about.ts`
  `matchingPackages`), `WebLink.tsx`; `mcp/AuditUndo.tsx` `ChangeUndoControl` shared by the activity log and the
  confirmation card (`agents/model.ts` `approvedWriteEntry` by `confirmation_id`); `mcp/auditNames.ts`; Save all
  through one `PickPath` folder and `SaveAttachments` (browser: one download per file). The mock core filters
  system keywords in tag reads (`api/mockMail.ts` `userFlagChange`).
- Stable tests (ADR 0271): `e2e/support/budget.ts` (`WEBKIT_SLOWDOWN`, `withOwnBudget` for server starts, desktop
  setup, axe scans and responsive steps; self-test `budget-helper.spec.ts`), `mailFrame.ts` `expectFrameMeasured`,
  the desktop-health reconnect and desktop-m5c `POP_OUT_TIMEOUT`; `scripts/stress.mjs` (load tool). `nail-store`
  `queue.rs` `ClaimGuard` exists before the claim (a pass cancelled mid-claim leaves nothing `in_flight`).

### R12

- Contract (ADR 0272): `nail_api::compose` `SendCopy` / `SendCopyKind` / `SendCopyState`, `send_copy_recipients`,
  `OutboxEntry.copies` (`partly_sent`, `missing_recipients`) and `Event::SendStatus.copies`, `Request::RetrySend` /
  `DismissSend` (slot `nail-core` `send_copies.rs`; store v31 `outbox.copies_json`, `nail-store`
  `send_copies.rs`); `nail_api::triage` `snooze_until_keyword` / `parse_snooze_until_keyword` / `snooze_until_of`
  and `keywords::SYSTEM_KEYWORD_PREFIXES` (generated, UI port `api/keywords.ts`); `domain::SummaryFacts` flattened
  into `MessageSummary` / `ThreadSummary` (`merge`), `security::SummaryWarning` / `summary_warning` (store v30
  `messages.attachment_count` / `invitation` / `warning`, `nail-store` `summary_facts.rs`);
  `mail_actions::TagStateCounts` / `TagState` / `TagMark` / `tag_key`, `Request::GetTagStates` (slot `nail-core`
  `tag_states.rs`; UI port `api/tagStates.ts`, vectors `tag-states.json`); `print::PrintMessage`,
  `MAX_PRINT_EMBED_BYTES`, `Request::GetPrintMessage` (slot in `nail-core` `print.rs`). Mocks:
  `api/mockMailActions.ts` (`GetTagStates`), `api/mockOutbox.ts` (copies, `behaviour.refusedBcc`),
  `features/print/mock.ts`; UI slot `features/sending` (`locales/*/sending.ftl`); rows read the typed facts
  (`widgets/MessageList.tsx` `messageTags` / `threadRow`).
- P3 printing and forwarding (ADR 0274): `nail-core` `print.rs` answers `GetPrintMessage` (membership in the job,
  the reader's HTML from `message_body`, signed `nail-proxy:` tokens served by `Service::remote_proxy` and embedded
  only with `PrintOptions::remote_images`), `print/render.rs` (finding `data:` / `nail-proxy:` references, the
  25 MiB budget, `left_out`); `features/print/PrintView.tsx` `HtmlBody` (shadow root with a `body` element,
  inert clicks, ready after `img.decode()`), part `print.html` in `PRINT_BASE_CSS`, `print.left-out`; forwards
  keep inline parts' `Content-ID` (`composer.rs` `original_message`). Tests: `nail-core` `tests/r12_print.rs`,
  `features/print/htmlPrint.test.tsx`, e2e `r12-p3-print.spec.ts` (web) and `desktop-m4c.spec.ts` (PDF).
- P1 tag line facts and tag states (ADR 0272): one core function fills the facts for every engine,
  `nail-core` `ingest::summary_facts(raw, parsed, headers_only)`, in the parallel prepare step and for bodies
  fetched on demand (`Store::attach_body` takes the facts); `nail-mime` `ParsedMessage::summary_facts` /
  `header_facts`, `links::warnings_of` (the one warnings rule); the invitation of a full body is
  `nail_itip::find_itip(raw)`'s method. Encrypted mail and headers-only rows store header facts only (unknown
  count). Rows from before v30 are filled at start-up: `search::run_maintenance` → `ingest::backfill_facts` →
  `Store::messages_missing_facts(after_rowid, limit)` / `Store::set_summary_facts`. Tag states:
  `Service::tag_states` → `mail_actions.rs` `resolve_tag_reach` (shared with `ResolveMailTargets`:
  `check_targets`, `resolve_reach`, `fresh_mark`, `answer_mark`) → `nail-store` `tag_states.rs`
  `Store::tag_state_counts` (one `json_each` query, then `TagStateCounts::count`).
- P2 partial sends and shared snoozes (ADR 0273): `crypto::secure_outgoing` returns each message with its
  `SendCopyKind`; `outbox.rs` builds the message again per attempt and `send_copies::plan_copies` skips copies
  already sent (`SendCopy::same_copy`); copies are recorded before and after each copy
  (`nail-store` `send_copies.rs` `record_send_copies`, `finish_send_with_copies`, `dismiss_send`); the Sent copy,
  answered flag, draft deletion, address collection, on-send rules and `message.sent` run once, with the first
  copy out. `RetrySend` / `DismissSend` in `nail-core` `send_copies.rs`; `CancelSend` refuses an entry with a copy
  out. Snooze: `nail-triage` sets / replaces / removes the wake-time keyword (`adopt`, `retime`); `snooze.rs`
  `follow_other_installations` reads `Store::hidden_folder_messages` on every poll, `rebind_moved` forgets a snooze
  another installation woke. Tests: `tests/security.rs` (refused Bcc copy), `tests/snooze_restart.rs` (two cores).
- P4 mail UI (ADR 0275): `widgets/MessageList.tsx` `factTags` (a known count decides the attachment tag, an
  unknown one falls back to the marker); `features/mail-actions/tags.ts` on `GetTagStates` for every target set;
  `features/sending` `copies.ts` (`partlySent` / `missingRecipients`, pinned by vectors `send-copies.json`) and
  `PartialSendNotice.tsx` (outbox row and status bar; "Send now" of a failed entry is `RetrySend`); the link and
  address menus' `slot "plugins"` lists matching `linkActions` (`features/menus` `pluginSlot.ts`, menu-only action
  `link.plugin-action`); `widgets/ReflowedText.tsx` + `plainReflow.ts` rejoin hard lines that do not fit. A new
  forward with inline images is saved once so the composer previews them (`features/composer/flows.ts`
  `previewCopiedImages`). Demo test controls `smtp-reject` / `smtp-accept`. e2e `r12-p4-list`, `r12-p4-reader`,
  `r12-p4-sending`.
- Review fixes: `outbox.rs` `build_copies` / `Built::into_sent` / `Service::run_side_effects` claim a sent
  message's side effects once (`nail-store` `send_copies.rs` `send_side_effects_owed`, `claim_send_side_effects`,
  store v33); `DismissSend` runs owed ones. Snoozed folders: `nail-store` `triage.rs` `mark_other_snoozed_folder`,
  `snoozed_folders_of` (store v32); `snooze.rs` `hidden_folders`, `unmarked_nail_snoozed_folders` (also used by
  `junk::snoozed_folder`), `untagged_snoozes`. Facts backfill once: `Store::facts_backfilled` /
  `mark_facts_backfilled`. `print/render.rs` `drop_images_without_source`. `nail_api::file_types` (the one
  extension / media-type table, used by `nail-mcp`, `nail-plugins` and `composer.rs` `unnamed_attachment`).
  UI: `features/sending/copies.ts` `sendCopyRecipients` (vectors), `features/mail-actions/tags.ts`
  `actsOnSelection`, `features/composer/inlineImages.ts` `showsInText`, quote-aware `plainReflow.ts`.

### R13

- Contract (ADR 0277): rule-condition keyword rule (`nail-rules` tag conditions read user tags through
  `nail_api::keywords::is_system_keyword`; issue `rule-issue-system-keyword` in `locales/en/core.ftl`); throttle
  window from the last failure (`nail-remote-auth` `throttle.rs`, `nail-store` `remote.rs`, no migration);
  `defaults/layout.kdl` the one source of the composer's `instances` (`features/composer/index.ts` registers
  nothing of its own); `format=flowed` decoded in `nail-mime` (module `flowed`, shared with `nail-compose`
  `flowed.rs`) into `MessageBody.text`; theme block `R13 P2` in `defaults/theme.kdl`.
- Core (integrated): `nail_mime::flowed` is public: `SIGNATURE_SEPARATOR`, `quote_depth`, `quote_prefix`,
  `needs_stuffing`, `flowed_params` (case-insensitive `format` / `delsp`), `decode_flowed(text, DelSp)`; `body_text`
  decodes every flowed `text/plain` part (decoded text has LF line ends; fixed text keeps the source's). The
  `nail-compose` encoder imports these rules; `nail_compose::SIGNATURE_SEPARATOR` re-exports
  `nail_mime::flowed::SIGNATURE_SEPARATOR`. `nail_store::ThrottleWindowFrom` (`FirstFailure` | `LastFailure`,
  `start(&ThrottleRecord)`) is the 4th argument of `Store::record_auth_failure`; `ThrottlePolicy::window_of(key)`
  picks it (address / account keys from the last failure, the global pairing key from the first within
  `global_window_secs`). `nail-rules` `condition.rs` refuses a system-keyword `tag` condition at compile time.
- UI (integrated): `features/pim/time.ts` holds the one `weekdayOf`; `ViewOptions.workDays` (from
  `CalendarPreferences.work_days`) drives `workingDaysFrom` / `workingDaysOf`. `features/pim/queries.ts`
  `RECENT_MAIL_EVENTS` invalidate `pimKeys.allRecentMail`. Pickers: `useFolderPlaces` / `folderIdName`
  (`widgets/pickers/sources.ts`) name a folder from every real account ("path (account)", or "Folder no longer
  available"). `ContactDialogs.tsx`: the groups window's one close guard also covers a typed new group name.
  `features/mail-actions/tags.ts` `tagSelection` / `tagSelectionName` (Fluent `tag-selection-name`) name the label
  windows' selection in list units. The compact event editor's time-zone chip grows in
  `features/pim/lookStyle.ts` `LOOK_BASE_CSS` (the PIM skin owns `pim.compact.chip`, so `skin.test.ts` forbids a
  `theme.kdl` rule for it); the empty `R13 P2` theme block was removed.

### R14

- Contract (ADR 0278): `nail-store` v34 `outbox.message_id` (`send_copies.rs` `Store::claim_outbox_message_id`,
  one Message-ID per outbox entry across copies and retries) and v35 `folders.keeps_keywords` (`triage.rs`
  `set_folder_keeps_keywords` / `folder_keeps_keywords`, from IMAP `PERMANENTFLAGS`); the flowed preview backfill
  marker (`flowed_backfill.rs` `flowed_previews_backfilled` / `mark_flowed_previews_backfilled`);
  `CalendarSettings.color_picked`; `nail_api::views::UI_STATE_FOCUSED_INBOX_OFF`; Fluent `tag-states-failed`
  (`mail-actions.ftl`) and `context-menu-key-meta` selecting on the viewer's `$os` (`menus.ftl`).
- Core (integrated, ADR 0279): `outbox::entry_message_id` claims the entry's Message-ID; `composer.rs`
  `build_draft_message` and `rule_mail.rs` `redirect_message` take the claimed `message_id`. `nail-proto-imap`
  `FolderStatus::keeps_keywords` (`Some(true)` with `\*`, `Some(false)` for a SELECT without it, `None` when no
  `PERMANENTFLAGS` came or for an EXAMINE without `\*`); the sync stores only `Some` values and opens a hidden
  Snoozed folder once with SELECT while its support is unknown. `snooze.rs` `sweeps()` reads `folders.keeps_keywords`;
  `WAKE_LABEL_GRACE_SECS` (24 h) and `is_empty_wake_label` drive `gmail::delete_empty_wake_labels` and
  `exchange::delete_empty_wake_categories` (each snooze poll, after the account's first full listing). APPEND
  sends every system flag (`MessageFlags::to_imap`), so a draft copy keeps `\Draft`; `composer::record_draft_copy`
  writes the draft's link before the local copy. `ingest::backfill_flowed_previews` (from `run_maintenance`
  after the facts backfill) uses `Store::messages_with_bodies` / `set_message_previews` / `body_rows_after` (the
  last shared with `messages_missing_facts`). `nail-testkit` mock IMAP: `PermanentFlags` (`Any` | `Listed` |
  `Omitted`) via `MockImapServer::set_permanent_flags` (SELECT answers by it; EXAMINE sends
  `PERMANENTFLAGS ()`); `Store::failed_exchange_op_count`.
- UI (integrated, ADR 0280): `features/mail-actions/tags.ts` `useTargetTags` reports a failed `GetTagStates`
  (every box mixed). `state/uiState.ts` `writeUiState` (the one cache-first UI-state write; `useSetUiState` wraps
  it); `features/exchange/focusedInbox.ts` keeps the Focused Inbox switch. `features/menus/keyLabels.ts`
  `useKeyLabel()`; `chordText` / `keyLabel` take the viewer's `Os`. `features/pim/colors.ts` `colorPicked` and
  `CalendarDialogs.tsx` `formColor`; the core applies the same rule (`nail_api::pim::CalendarSettings::stored` /
  `is_color_picked`, in `pim/sources.rs` create / update), pinned by the `calendar-colors` test vectors. The
  account setup (`widgets/AccountSetup.tsx`, `widgets/forms.tsx`) offers the Gmail API when discovery proposed it.
  e2e helpers: `support/pim.ts` (`openContactCard`, `setWorkDays`, `ALL_WEEKDAYS`), `support/palette.ts`
  (`paletteShortcuts`), `support/eventEditor.ts` `sweepEditorLayout`. The empty `R14 P2` theme block was removed.

### R15

- Contract (ADR 0281): the snooze-restart flake was a race in the code (records stored before the hiding writes
  were queued; a poll in between forgot the snooze), so snoozing becomes one store transaction like
  `Store::wake_snoozed`. `nail_api::keywords::carried_tags` / `TagTarget` (the tags a copied or moved message takes
  into another account) and `is_imap_keyword` (the one IMAP keyword check, used by `nail-proto-imap` `flags.rs`);
  `ExchangeMailEngine::hidden_folder` (the hidden Snoozed folder on Graph / EWS, default `unsupported`);
  `GMAIL_API_HOST` in the generated `constants.ts`.
- Core (integrated, ADR 0282): snoozing is one store transaction — `nail-triage` `SnoozeScheduler::plan` (no save) /
  `take`; `Service::snooze_now` holds the scheduler lock from the plan to the commit; `triage::snooze_in_tx` is
  shared by `Store::snooze_hidden` (the `SnoozeMessages` request) and `apply_mail_batch_part`
  (`MailBatchPlan::snoozes`, `NewSnooze`). Exchange Snoozed folder: `nail_exchange::engine_glue::hidden_folder` (find
  or create; Graph `includeHiddenFolders` / `isHidden`, EWS shallow `FindFolder` / `PR_ATTR_HIDDEN`);
  `nail-core` `exchange/snoozed.rs` records the server folder on the first replayed move and looks it up each sync
  pass; the EWS folder tree skips hidden folders, and the folder tree sync keeps the marked Snoozed folder's record.
  Wake-time keywords go to Exchange as categories. `nail-proto-imap`: a SELECT without `PERMANENTFLAGS` keeps
  keywords (`Some(true)`), an EXAMINE without it stays `None`. Tags across accounts: `RemoteWrite::Append { tags }`
  (`api_moves.rs`); IMAP APPEND sends `carried_tags` as keywords (none where a folder
  keeps only listed keywords), Gmail creates missing labels, Graph / EWS write categories. `pim/sources.rs` lists
  `exchange:<account>` (named after the account). Mock EWS: `FindFolder`, `CreateFolder`, test helper
  `parent_folder`. Tests: `tests/snooze_restart.rs` (`a_snooze_survives_a_stop_at_each_step`, polls during snoozes),
  `tests/tags_across_accounts.rs`, `tests/exchange.rs` (snooze round trips for Graph and EWS).
- UI (integrated, ADR 0283): the account setup always offers the Gmail API (`withSetupProtocol`, `gmailIncoming`
  with `GMAIL_API_HOST`). `CalendarGroup` carries `sourceId` / `accountId`; `sourceName(t, source, id, account?)`
  falls back to the account's name. `features/pim/queries.ts` `invalidateWhileLoading` cancels a query's first
  fetch before invalidating (the PIM event handler). e2e helpers: `support/slowCore.ts` `slowAnswers` (hold the
  core's answer to a request), `support/mailArrival.ts` `waitUntilWorkWatches` / `deliverFromGrace`, `support/pim.ts`
  `recentMailButton`.

### Release paths

- ADR 0284: release builds remap the build machine's folders in the compiler (`scripts/lib/build-paths.mjs`
  `buildPaths` / `releaseCargoEnv`: home, cargo home, rustup home, toolchain sysroot, build folders, checkout →
  `~`, `cargo`, `rustup`, `rust`, `build`, `nail`; through `CARGO_ENCODED_RUSTFLAGS`, added to `RUSTFLAGS`;
  cargo configuration with `rustflags` is refused; C code: `msvcTrimOptions`, `/d1trimfile` in `_CL_`). No `CARGO_MANIFEST_DIR` in code that ships:
  `nail_build_info::dev_ui_dist` (debug builds only) is the UI fallback of `nail serve` and the remote UI;
  `nail_testkit::demo_crypto_fixture` embeds the S/MIME files the demo seeds use. `scripts/lib/release-scan.mjs`
  scans shipped files (UTF-8 and UTF-16LE, zip entries) for those folders, the OS user name and the private patterns;
  `build-installer.mjs` scans the payload before `tauri bundle` and the artifacts, `release:prepare` the release
  folder before it commits or copies; `npm run release:scan -- <path>` by hand.

### V1

- Contract (ADR 0285, schema v36 `migrations/v36.sql`): `nail-store` `sieve_history.rs` (`SieveHistory` in
  `sieve_state.history`: the scripts a server ran with rule digests; `stale` = rules running in their old form,
  `active_now` = what became of each on disk, `ran_at` = whether a rule ran on the server for a message delivered at a
  time), `SieveRecord::places` (where the script is or may be), `Arrival` /
  `rule_inbox.delivered_at`; `copy_attempt.rs` (`CopyAttempt`, `Store::record_copy_attempt`: the target's state before
  a copy is filed); `write_failures.rs` (`Store::failed_writes` over all four queues, `finish_attempt`). `nail-api`:
  `WriteQueue` (the queues and their operation ids), `OpFailure.queue`, `StaleServerRule` in
  `SieveAccountStatus.stale_rules`. `nail-core`: `gmail_labels.rs` and `exchange/ops.rs` replay the label and Exchange
  queues (split from `gmail.rs` / `exchange/sync.rs`); `replay.rs` `AfterFailure` decides for them and the folder queue
  between another attempt and giving up. `dates.rs` `unix_of` reads RFC 3339 times. `nail_util::row_id::parse_row_id`.
- Sieve (ADR 0285): `nail-core` `sieve.rs` records an upload as unconfirmed before it starts and settles it at the next
  login; `rules.rs` `ServerRules::ran` leaves out what the server ran for a message delivered at
  `Arrival::delivered_at` (`ingest.rs` `IngestReport::arrivals`, from the IMAP `INTERNALDATE`); `active_placements`
  lists where the rules run now (the mock core's port is pinned by the `sieve-active` ts-vectors). UI:
  `features/sieve/Sieve.tsx` part `sieve-status.stale`. Tests: `tests/m2c_wired.rs`, e2e `v1-p1-sieve-stale.spec.ts`.
- Moves between accounts (ADR 0286): `replay/copies.rs` (`Earlier`, `same_message`, text `move-copy-unclear` in
  `core-moves.ftl`), `api_moves.rs`. Rows of waiting and failed moves survive a sync: `queue.rs` `has_held_op`,
  `Store::is_moved_in`. `revert_move_out` undoes a dismissed move by UID or remote id; `DismissedOps::removed` are rows
  the server's own copy replaces. What a dismissed write leaves at the source is fetched again: `sync_refetch` by UID,
  `remote_refetch` (schema v37) by remote id (`refetch` in `gmail.rs` and `exchange/sync.rs`,
  `ExchangeMailEngine::fetch_item`); `Store::held_remote_ids` keeps listings from storing it before, and
  `ingest.rs` `api_message_id` finds it a free id. `Store::claim_remote_id` gives a moved row the id its synced copy
  holds. Tests: `tests/moves_between_accounts.rs` with the fixture `tests/cross_account/mod.rs`
  (shared with `tags_across_accounts.rs`); mock controls `MockImapServer::lose_answer_to` (the command is carried
  out, its answer lost) and `clear_errors` of the API mocks.
- Failed writes (ADR 0287): `nail-store` `write_failures.rs` is the one place that counts, lists, retries and dismisses
  failures, over `WriteQueue::ALL`; `gmail.rs` and `exchange.rs` bring the local side of their queues. `nail-core`
  `ops_summary.rs` holds `RetryOp` too. Tests: `nail-store` `tests/integration/write_failures.rs`, e2e
  `v1-failed-writes.spec.ts`.
- Encrypted attachments over MCP (ADR 0285): `nail-mcp` `CoreData::attachment` asks the core's `GetMessage` /
  `GetMessageAttachment`; `readable_message` downloads a headers-only body before it checks the `encrypted` grant;
  `plugin_host.rs` `refuse_encrypted` checks before and after a read. `nail_util::mime_text::PGP_MESSAGE_BEGIN` / `_END`.
