# 0274 — Printing HTML mail and forwarding inline images

Status: accepted (2026-12-03)

## Context

ADR 0272 (section 5) fixed the shape of `GetPrintMessage`: the reader's HTML made self-contained by the core,
rendered by the print view in a shadow root of its own document. This ADR records how the printing package
builds it, and the result of the R12 check "forwards of HTML mail with inline images" (backlog row
"Forwarding HTML with inline images").

## Decision

### Print body (`nail-core` `print.rs`, `print/render.rs`)

1. **Source.** The print body starts from what `GetMessage` gives the reader (`reader_html`, else
   `sanitized_html`), so sanitizing, inline images (`cid:` already embedded as `data:` URLs), remote-content
   permissions and decryption are the reader's own code paths. Nothing is sanitized a second time.
2. **Membership.** A message prints in a job when it is the job's message or one of the messages `GetThread`
   lists for the job's thread (the ones the print view shows); otherwise `not_found`
   `print-message-not-in-job`. Text-only mail answers `html: null`.
3. **Remote resources.** Allowed remote content reaches the reader as signed `nail-proxy:` URLs. The print body
   replaces each one: only a token that verifies for this message (`Signer::verify`, `Purpose::Resource`, same
   message id) counts, so text in the mail that only looks like one stays. With `PrintOptions::remote_images`
   the token is served by the core's proxy (`Proxy::serve`: the allow-list check, the fetch rules and limits
   of ADR 0041 apply unchanged) and becomes a `data:` URL of the proxy's content type; without it, or when the
   proxy refuses or fails, the reference is removed. Blocked content (no permission) is not in the reader's
   HTML at all and is counted from `remote_content.resources`.
4. **Budget.** `MAX_PRINT_EMBED_BYTES` counts decoded bytes per occurrence: the inline images first, in
   document order, then the remote resources in document order. What does not fit is removed. Every removed
   or never-present reference counts in `left_out`.
   An `<img>` left without a source (blocked remote images have none in the reader's HTML; removed references
   leave an empty one) is dropped from the print body (`render::drop_images_without_source`): the shadow root
   has no theme, so it would print as the browser's broken-image glyph (review fix). The left-out note
   counts it.
5. **Scanning.** References are found in the sanitizer's serialized output, where every URL is in a
   double-quoted attribute or a CSS `url(…)` (quotes escaped as `&quot;` inside `style` attributes). No HTML
   parser is added.

### Print view (`ui/src/features/print/PrintView.tsx`)

1. **Rendering.** For a message with an HTML body the view asks for its print body (`printMessageKey`) and
   renders it into the open shadow root of a `print.html` element, inside a `body` element of the shadow tree:
   the mail's `body { … }` rules (which the sanitizer keeps from `<body>` attributes and style sheets) then
   apply as in the reader, scoped to that message. Clicks inside are inert (a printout has no navigation).
2. **Ready.** The view reports `PrintViewReady` once no query runs and every image of every print body
   decoded (`HTMLImageElement.decode`), so the desktop's hidden window prints with the images in place.
3. **Left out.** `left_out > 0` shows the note `print-left-out` below the message (part `print.left-out`).
4. **Fallback.** Without a print body (text-only mail, a core that answers `unsupported`) the text prints as
   before. "Include quoted text" applies to text only: HTML mail prints as the reader shows it.
5. **Desktop and web.** The shell needs no change: the hidden window loads the same view and waits for the
   ready signal; WebView2's `PrintToPdf` and the browser's print print the shadow tree with the page.

### Forwards of HTML mail with inline images (`nail-core` `composer.rs`)

The check found the bug: a forward copied the original's parts as plain attachments, so the forwarded HTML's
`cid:` references pointed at nothing (no preview, and the sent forward had the picture only as an attachment).
A forward now copies the parts with their `Content-ID` like a continued draft (`copy_attachments(raw, true)`):
the message builder puts the parts the HTML references into `multipart/related` and sends the others (and all
of them for a plain-text forward) as attachments. A part without a file name gets the extension of its type
(`attachment-1.gif`, from the one table `nail_api::file_types`), and the composer marks a part "in text" only in
an HTML draft (review fix).

## Consequences

- HTML mail prints and saves as PDF with its layout and pictures on the desktop and in the browser, without
  network access from the print view.
- A forward of HTML mail sends its inline pictures inline. The composer previews them once it can fetch them:
  its preview loader (`features/composer/inlineImages.ts`) serves saved drafts only (`GetDraftAttachment`
  needs a draft id), so an unsaved forward shows the pictures' alt text until it is saved (follow-up for the
  composer).
