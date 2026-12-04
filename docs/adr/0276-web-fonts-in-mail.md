# 0276 — Web fonts of HTML mail, loaded like remote images

Status: accepted (2026-12-04)

## Context

Designed HTML mail (shop receipts, newsletters) often brings its own web
fonts through `@font-face` rules in `<style>`. The style-sheet filter
(ADR 0140, `crates/nail-mime/src/css.rs`) dropped every `@font-face`,
because a font source loads from anywhere. Such mail looked noticeably
different from webmail, which shows those fonts.

A font is a remote resource like an image: loading it tells the sender
that and where the mail was read. Nail already has one rule for that: remote
content is blocked until the user allows it (once, per message, per sender
or per domain; ADRs 0036, 0048) and then loads only through the core's
proxy (ADR 0038), which refuses private targets and caps size and type.

## Decision

1. **`@font-face` is kept under the remote-content rule.** `css.rs` keeps an
   `@font-face` rule (at any `@media` / `@supports` depth) with only the
   descriptors `font-family`, `src`, `font-weight`, `font-style`,
   `font-stretch`, `font-display` and `unicode-range`; every value passes the
   same forbidden-text and string checks as declarations, and every
   descriptor but `src` holds no function at all.
2. **`src` holds only `url(...)` sources** with `format(...)` / `tech(...)`
   hints of plain names and strings. A remote source (`http`, `https`, `//`)
   is counted as a remote resource and removed while remote content is
   blocked, or rewritten to a signed `nail-proxy:` URL when allowed (the
   same `Context::replace` as images). `cid:` sources resolve like inline
   images; `data:` sources are kept when their type is a font
   (`font/*`, `application/font-*`, `application/x-font-*`,
   `application/vnd.ms-opentype`, `application/octet-stream`). `local(...)`
   is dropped: it would let a mail probe which fonts are installed
   (fingerprinting). A rule without a family or without a source left is
   dropped, so a blocked mail contains no remote font address at all.
3. **Fonts are counted apart.** `SanitizedHtml::remote_fonts` /
   `ParsedMessage::remote_fonts` count the remote font sources (included in
   `remote_resources`); the core passes them on as
   `RemoteContentInfo::fonts`. With fonts the bar says "Nail blocked N
   images, fonts or other files from the internet in this message" ("1 font"
   when the font is the only file); without fonts the text stays as before.
4. **The proxy answers font loads.** It already passed `font/woff`,
   `font/woff2`, `font/ttf`, `font/otf` (and the old `application/*`
   aliases) within its size cap. Font loads from the sandboxed
   (opaque-origin) mail document are CORS requests, so
   `Access-Control-Allow-Origin: *` moves into the shared
   `nail_proxy::RESPONSE_HEADERS`: web mode had it on its own, the desktop
   app's `nail-proxy` protocol did not. The bytes are public and the token
   is the capability. The reader's CSP already allows `font-src` from the
   proxy origin only when the message's content is allowed.

Nothing else in the filter changes: comments are stripped first, no `<`
survives, `@import` and the other at-rules stay dropped, depth limits stay.

## Consequences

- Allowed designed mail shows in its own fonts; blocked mail looks as
  before, and the bar names fonts so the user knows what loading brings.
- Tests: `css.rs` / `sanitize.rs` unit tests (blocked, allowed, `cid:`,
  odd and malformed rules), the mail-parse test, the proxy's type list and
  headers, Vitest for the bar's wording, and an e2e test against
  `demo-multi`, whose mock image host serves a tiny TrueType font made in
  code (`nail_testkit::font`, no third-party licence).
