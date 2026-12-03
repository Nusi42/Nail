import { Fragment, useEffect, useId, useMemo, type ReactNode } from "react";
import { errorMessageIdOf } from "../api/client";
import { FocusMoveButton, MessageCategories } from "../features/exchange";
import { MessageLabels } from "../features/gmail";
import { AttachmentPreviewPane, PluginBadges, PluginBanners } from "../features/plugins";
import { InvitationCard } from "../features/scheduling";
import type { Address, MessageBody } from "../api/generated";
import { useLabel, useLocale, useT } from "../i18n/I18nProvider";
import { optionBool, optionList, type WidgetProps } from "../layout/widgetRegistry";
import { useComposeContext } from "../state/hooks";
import { findSummary, setFlags } from "../state/mailOps";
import { useMessage } from "../state/queries";
import { useUi } from "../state/uiStore";
import { useReaderCss } from "../theme/ThemeProvider";
import { isDesignedMail, proxyBase, readerDocument } from "../theme/reader";
import { FULL_DATE_TIME, formatDateTime } from "../i18n/format";
import { AttachmentList } from "./AttachmentList";
import { LinkedText } from "./LinkedText";
import { LocalMailFrame, RemoteMailFrame } from "./MailFrame";
import { ReflowedText } from "./ReflowedText";
import type { MailLinkReport } from "./mailLinks";
import { useMailLinks } from "./ReaderLinks";
import { splitQuotes } from "./ThreadViewModel";
import { cardShowsSubject, useReaderCard } from "./ThreadViewScope";
import { useWindowMessage } from "../features/mail-actions/messageWindow";

/** Header fields the widget can show (`headers` option). */
export const HEADER_FIELDS = ["from", "to", "cc", "reply-to", "date"] as const;
type HeaderField = (typeof HEADER_FIELDS)[number];

function isHeaderField(value: string): value is HeaderField {
  return (HEADER_FIELDS as readonly string[]).includes(value);
}

/**
 * The addresses of a header field, each its own part (R10, ADR 0264: a
 * right-click on one opens `context:message-view.address`); `null` when
 * there are none.
 */
function formatAddresses(addresses: readonly Address[]): ReactNode {
  if (addresses.length === 0) return null;
  return addresses.map((a, index) => (
    <Fragment key={index}>
      {index > 0 && ", "}
      <span data-part="message-view.address" data-address={a.email} data-name={a.name ?? undefined}>
        {a.name ? `${a.name} <${a.email}>` : a.email}
      </span>
    </Fragment>
  ));
}

function headerValue(message: MessageBody, field: HeaderField, locale: string): ReactNode {
  const h = message.headers;
  switch (field) {
    case "from":
      return formatAddresses(h.from);
    case "to":
      return formatAddresses(h.to);
    case "cc":
      return formatAddresses(h.cc);
    case "reply-to":
      return formatAddresses(h.reply_to);
    case "date": {
      if (!h.date) return null;
      return formatDateTime(h.date, locale, FULL_DATE_TIME);
    }
  }
}

/**
 * The HTML body in a sandboxed frame without mail scripts, sized to its
 * content (P3, ADR 0164; `MailFrame.tsx`): from the remote UI's separate
 * sandbox origin when the core names one (`render_url`), else as `srcdoc`
 * (set through the Trusted Types policy). The reader (or the card feed)
 * scrolls as a whole; mail with its own design (`data-state~="designed"`)
 * gets a wider column than the reading width. Its links never navigate the
 * frame: `onLink` follows them (ADR 0206, `ReaderLinks.tsx`).
 */
function Body({
  message,
  quotesFold,
  onLink,
}: {
  message: MessageBody;
  quotesFold: boolean;
  onLink: (report: MailLinkReport) => void;
}) {
  const t = useT();
  // The reader's form (inline images embedded as data: URLs) when the core sends one.
  const html = message.reader_html ?? message.sanitized_html;
  const designed = html !== null && isDesignedMail(html);
  const css = useReaderCss(designed);
  const renderUrl = message.render_url ?? null;
  const srcDoc = useMemo(
    () => (html === null || renderUrl !== null ? null : readerDocument(html, css, proxyBase())),
    [html, css, renderUrl],
  );
  const title = t("message-view-body-title", { subject: message.headers.subject });
  if (html !== null && renderUrl !== null) {
    return (
      <RemoteMailFrame
        renderUrl={renderUrl}
        css={css}
        title={title}
        designed={designed}
        onLink={onLink}
      />
    );
  }
  if (srcDoc !== null) {
    return <LocalMailFrame srcDoc={srcDoc} title={title} designed={designed} onLink={onLink} />;
  }
  if (!quotesFold) {
    return <ReflowedText part="message-view.text" text={message.text} onLink={onLink} />;
  }
  // In a card of the conversation feed (P2): quoted lines fold away — the
  // feed shows the earlier messages themselves.
  return (
    <div data-part="message-view.text">
      {splitQuotes(message.text).map((block, index) =>
        block.quoted ? (
          <details key={index} data-part="message-view.quote-block">
            <summary data-part="message-view.quote-toggle">{t("thread-view-show-quote")}</summary>
            <pre data-part="message-view.quote">
              <LinkedText text={block.text} onLink={onLink} />
            </pre>
          </details>
        ) : (
          <ReflowedText
            key={index}
            part="message-view.text-block"
            text={block.text}
            onLink={onLink}
          />
        ),
      )}
    </div>
  );
}

/**
 * Label chips / category of a Gmail message, or the category chips and the
 * Focused / Other move of an Exchange message (from the cached summary).
 */
function summaryOf(ctx: ReturnType<typeof useComposeContext>, id: MessageBody["id"]): ReactNode {
  const summary = findSummary(ctx.queryClient, id);
  if (summary?.gmail) return <MessageLabels message={summary} />;
  if (summary?.exchange) {
    return (
      <>
        <MessageCategories message={summary} />
        <FocusMoveButton message={summary} />
      </>
    );
  }
  return null;
}

/** Headers and body of the selected message. */
export function MessageView({ node }: WidgetProps) {
  const t = useT();
  const label = useLabel();
  const locale = useLocale();
  // R10 (ADR 0264): a message window shows its own message.
  const windowMessage = useWindowMessage();
  const selectedMessage = useUi((s) => s.selectedMessageId);
  const selectMessage = useUi((s) => s.selectMessage);
  const selectThread = useUi((s) => s.selectThread);
  const selectedId = windowMessage ?? selectedMessage;
  const query = useMessage(selectedId);
  const fields = optionList(node, "headers", ["from", "to", "cc", "date"]).filter(isHeaderField);
  const markRead = optionBool(node, "mark-read", true);
  const ctx = useComposeContext();
  const ids = useId();
  const message = query.data;
  // Inside a card of the conversation feed (P2): the feed's header shows the
  // subject and the card's header the sender, so the card shows neither —
  // unless the message's subject says something the heading does not (the
  // real subject of an encrypted message; P2 integration).
  const card = useReaderCard();
  const inCard = card !== null;
  const accountId = message ? (findSummary(ctx.queryClient, message.id)?.account_id ?? null) : null;
  // ADR 0206: the hovered link's status overlay, clicks followed by the reader.
  const links = useMailLinks(message?.id ?? null, message?.warnings);

  // Reading a message marks it as read (a queued write, like any other).
  const loadedId = message?.id ?? null;
  useEffect(() => {
    if (!markRead || loadedId === null) return;
    const summary = findSummary(ctx.queryClient, loadedId);
    if (summary && !summary.flags.seen) {
      // Quiet: a failed mark-as-read is retried the next time the message is read.
      setFlags(ctx, [loadedId], { seen: true }, { quiet: true }).catch(() => null);
    }
  }, [markRead, loadedId, ctx]);

  let content: ReactNode;
  if (selectedId === null) {
    content = <div data-part="message-view.empty">{t("message-view-empty")}</div>;
  } else if (query.isError) {
    content = <div data-part="message-view.error">{t(errorMessageIdOf(query.error))}</div>;
  } else if (!message) {
    content = <div data-part="message-view.loading">{t("message-view-loading")}</div>;
  } else {
    const previewId = (index: number) => `${ids}-preview-${String(index)}`;
    content = (
      // One centred column (M5a): header, attachments and body share their
      // left edge; text lines stay at a readable length.
      <div data-part="message-view.column">
        <header data-part="message-view.header">
          {(card === null || cardShowsSubject(message.headers.subject, card)) && (
            <h1 data-part="message-view.header.subject">
              {message.headers.subject || t("common-no-subject")}
            </h1>
          )}
          {fields.map((field) => {
            const value = headerValue(message, field, locale);
            if (!value) return null;
            return (
              <div key={field} data-part="message-view.header.field" data-field={field}>
                <span data-part="message-view.header.label">{t(`message-header-${field}`)}</span>
                <span data-part="message-view.header.value">{value}</span>
              </div>
            );
          })}
          <PluginBadges messageId={message.id} />
        </header>
        {summaryOf(ctx, message.id)}
        <InvitationCard messageId={message.id} invitation={message.invitation ?? null} />
        <PluginBanners messageId={message.id} />
        <AttachmentList message={message} accountId={accountId} previewId={previewId} />
        <Body message={message} quotesFold={inCard} onLink={links.onLink} />
        {message.attachments
          .filter((a) => !a.inline)
          .map((a) => (
            <AttachmentPreviewPane
              key={a.index}
              id={previewId(a.index)}
              messageId={message.id}
              attachment={a}
              accountId={accountId}
            />
          ))}
      </div>
    );
  }

  if (inCard) {
    // The card is the message's article: no landmark or label of its own.
    return (
      <div
        data-part="message-view"
        data-state="card"
        data-key-context="reader"
        data-message={message?.id}
        aria-busy={query.isFetching}
      >
        {content}
        {links.status}
      </div>
    );
  }

  // In a message window, its message becomes the selection as soon as the
  // pointer or the focus is in it (like a card of the feed), so the
  // window's menus and keys act on it.
  // The message alone, never a conversation of the list.
  const selectOwn = () => {
    if (windowMessage === null || selectedMessage === windowMessage) return;
    selectMessage(windowMessage);
    selectThread(null);
  };
  const own = windowMessage === null ? {} : { onPointerDown: selectOwn, onFocus: selectOwn };
  return (
    <article
      data-part="message-view"
      data-key-context="reader"
      data-node-id={node.id ?? undefined}
      data-message={message?.id}
      data-state={windowMessage === null ? undefined : "window"}
      tabIndex={-1}
      aria-label={node.label ? label(node.label) : t("common-message")}
      aria-busy={query.isFetching}
      {...own}
    >
      {content}
      {links.status}
    </article>
  );
}
