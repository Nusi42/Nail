/**
 * The document rendered inside the sandboxed reader iframe.
 *
 * The iframe has `sandbox="allow-scripts"` and an opaque origin — never
 * `allow-same-origin` (ADR 0212, `frameHeight.ts`) — and the document
 * carries its own Content-Security-Policy: the one frame script
 * (`FRAME_SCRIPT`, by its hash; it reports height, links and the context
 * menu to the app origin in the root's `FRAME_PARENT_ATTRIBUTE`), inline
 * styles, `data:` images/fonts and — for remote content the user allowed —
 * the core's proxy; nothing else. Inline (`cid:`) images arrive as `data:` URLs: the core
 * resolves them when it builds the body (P1 WP190), because a `srcdoc`
 * document also inherits the page's policy, which allows no `cid:`.
 *
 * The mail's own style sheets come first in the body (the core keeps them,
 * filtered); the reader's rules below give way to them: colours sit at zero
 * specificity (`:where`), and the reading width and the dark-mode handling
 * apply only to mail without its own design (`DESIGNED`).
 *
 * The core's sanitizer removes remote content or, when allowed, rewrites it to signed `nail-proxy:<token>` URLs (ADR 0038),
 * which this module points at the transport's proxy: `/api/proxy/<token>`
 * in the browser, the `nail-proxy` protocol in the desktop app.
 */
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  FRAME_PARENT_ATTRIBUTE,
  FRAME_SCRIPT,
  FRAME_SCRIPT_SOURCE,
  PROXY_PATH,
  PROXY_URL_SCHEME,
  type ResolvedTheme,
} from "../api/generated";
import { isSafeValue, resolveTokenRefs } from "./compile";
import { ACCENT_BAR } from "./declarations";

export { PROXY_PATH, PROXY_URL_SCHEME } from "../api/generated";

/** CSP of the reader document that may load through the proxy at `origin` (`null`: nothing remote). */
export function readerCsp(proxyOrigin: string | null): string {
  const remote = proxyOrigin === null ? "" : ` ${proxyOrigin}`;
  return `default-src 'none'; script-src ${FRAME_SCRIPT_SOURCE}; style-src 'unsafe-inline'; img-src data:${remote}; font-src data:${remote}; form-action 'none'; base-uri 'none'`;
}

/** CSP of the reader document (nothing remote). */
export const READER_CSP = readerCsp(null);

/**
 * Where `nail-proxy:<token>` points in this window: the desktop app's
 * protocol, or the page's own proxy route.
 */
export function proxyBase(win: Window = window): string | null {
  if ("__TAURI_INTERNALS__" in win) return convertFileSrc("", "nail-proxy");
  const { protocol, origin } = win.location;
  return protocol === "http:" || protocol === "https:" ? `${origin}${PROXY_PATH}` : null;
}

/** The origin of a proxy base URL (for the CSP). */
function originOf(base: string): string | null {
  try {
    return new URL(base).origin;
  } catch {
    return null;
  }
}

function safe(value: string, fallback: string): string {
  return isSafeValue(value) ? value : fallback;
}

/**
 * Inside the reader document: what marks mail that brings its own design —
 * a style sheet (the core places it first in the body), layout tables or
 * its own backgrounds. Such mail keeps its width and colours.
 */
const DESIGNED = ":has(> style, table, [bgcolor], [background], [style*='background'])";

/** The same test on the sanitized HTML, for the frame's surroundings. */
export function isDesignedMail(sanitizedHtml: string): boolean {
  return /<style[\s>]|<table[\s>]|\s(bgcolor|background)=|style="[^"]*background/i.test(
    sanitizedHtml,
  );
}

/** The token mode whose colours paint designed mail's light paper. */
const PAPER_MODE = "print";

/** Room below a mail's last line. */
const BOTTOM_ROOM = "24px";

/** Designed mail on the light "paper": the text keeps off its edges. */
const PAPER_PADDING = `12px 16px ${BOTTOM_ROOM}`;

/** Quoted text: a small indent, then the quote bar, then the text. */
const QUOTE_INDENT = "4px";
const QUOTE_PADDING = "12px";

/** The text and link colours, at zero specificity: the mail's own rules always win. */
function colours(fg: string, bg: string, link: string): string[] {
  return [
    `:where(body) { color: ${fg}; background-color: ${bg}; }`,
    `:where(a) { color: ${link}; }`,
  ];
}

/**
 * Reader stylesheet for `mode`, with all token references resolved.
 * `designed` = the mail brings its own design (`isDesignedMail`, decided
 * outside the frame: CSS cannot nest `:has()`, so the document cannot test
 * it on `:root`). In the smart dark mode such mail is drawn on a light
 * "paper" in the theme's print colours, with a light colour scheme for its
 * links, scrollbars and form controls.
 */
export function readerCss(theme: ResolvedTheme, mode: string, designed = false): string {
  const r = (value: string, fallback: string) =>
    safe(resolveTokenRefs(value, theme, mode), fallback);
  const m = theme.message;
  const fg = r("var(--nail-color-fg)", "CanvasText");
  const bg = r("var(--nail-color-bg)", "Canvas");
  const muted = r("var(--nail-color-fg-muted)", "GrayText");
  const subtle = r("var(--nail-color-bg-subtle)", "Canvas");
  const accent = r("var(--nail-color-accent)", "LinkText");
  const dark = mode === "dark" || mode === "high-contrast";
  const paper = designed && mode === "dark" && m.html_dark_mode === "smart";
  const rules = [
    `:root { color-scheme: ${dark && !paper ? "dark" : "light"}; }`,
    // `break-word`, not `anywhere`: both break a word too long for its line, but `anywhere` also
    // lets table cells shrink below their words, so a designed mail's amounts stand one character per line.
    `body { margin: 0; padding: 0 0 ${BOTTOM_ROOM}; font-family: ${r(m.font_family, "sans-serif")}; font-size: ${r(m.font_size, "14px")}; line-height: ${r(m.line_height, "1.5")}; overflow-wrap: break-word; }`,
    ...colours(fg, bg, accent),
    // The reading width only for mail without its own layout.
    `body:not(${DESIGNED}) > * { max-width: ${r(m.max_width, "none")}; }`,
    `img { max-width: 100%; }`,
    // Without a source (blocked, missing) an image keeps its width / height attributes as a placeholder box.
    // An image with a height attribute keeps it after loading too, like other mail programs: spacers and
    // pictures whose own proportions differ from the attributes must not grow (ADR 0144).
    `img[src]:not([height]) { height: auto; }`,
    // Blocked, missing or failed images: their alt text in a quiet frame
    // instead of the browser's broken-image icon (Chromium draws ::after
    // only for images that did not load).
    `img:not([src])[alt]:not([alt=""]) { outline: 1px dashed ${muted}; outline-offset: -1px; color: ${muted}; font-size: 0.85em; }`,
    `img[alt] { position: relative; }`,
    `img[alt]::after { content: attr(alt); position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; overflow: hidden; padding: 2px; box-sizing: border-box; border: 1px dashed ${muted}; font-size: 0.85em; line-height: 1.2; text-align: center; color: ${muted}; background-color: ${subtle}; }`,
    `img[alt=""]::after { border: none; background-color: transparent; }`,
    `pre, code { font-family: ${r(m.text_font_family, "monospace")}; white-space: pre-wrap; }`,
  ];
  m.quote_colors.forEach((color, index) => {
    const selector = Array.from({ length: index + 1 }, () => "blockquote").join(" ");
    rules.push(
      `${selector} { margin: 0 0 0 ${QUOTE_INDENT}; padding-left: ${QUOTE_PADDING}; border-left: ${ACCENT_BAR} solid ${r(color, "currentColor")}; }`,
    );
  });
  if (dark && m.html_dark_mode === "invert") {
    rules.push(
      "html { filter: invert(1) hue-rotate(180deg); } img { filter: invert(1) hue-rotate(180deg); }",
    );
  } else if (mode === "high-contrast" && m.html_dark_mode !== "off") {
    // High contrast forces the theme's colours on every mail, designed or not.
    rules.push(
      `html, body { background-color: ${bg} !important; color: ${fg} !important; }`,
      `body * { background-color: transparent !important; color: ${fg} !important; }`,
      `a, a * { color: ${accent} !important; }`,
    );
  } else if (dark && m.html_dark_mode === "smart") {
    if (paper) {
      // Designed mail keeps its own colours on a light "paper", as its author
      // drew it: the theme's print colours (white paper, dark text, a link
      // colour readable on white), after the rules above so they win.
      // A theme without print colours gets a plain white paper.
      const p = (value: string, fallback: string) =>
        !(PAPER_MODE in theme.modes)
          ? fallback
          : safe(resolveTokenRefs(value, theme, PAPER_MODE), fallback);
      rules.push(
        ...colours(
          p("var(--nail-color-fg)", "#1f1f1f"),
          p("var(--nail-color-bg)", "#ffffff"),
          p("var(--nail-color-accent)", "#0b57d0"),
        ),
        // The text keeps off the paper's edge (the mail's own body padding
        // still wins: its style comes later).
        `body { padding: ${PAPER_PADDING}; }`,
      );
    } else {
      // Plain mail takes the theme's colours.
      rules.push(
        `body:not(${DESIGNED}) * { background-color: transparent !important; color: ${fg} !important; }`,
      );
    }
  }
  return rules.join("\n");
}

/** `value` escaped for a double-quoted HTML attribute. */
function attributeValue(value: string): string {
  return value.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;");
}

/**
 * Full `srcdoc` for a sanitized HTML body. With a `proxy` base, signed
 * `nail-proxy:` URLs load through it; without one they stay unloadable.
 * The frame script reports to `parent` (this window's origin).
 */
export function readerDocument(
  sanitizedHtml: string,
  css: string,
  proxy: string | null = null,
  parent: string = window.location.origin,
): string {
  const usesProxy = proxy !== null && sanitizedHtml.includes(PROXY_URL_SCHEME);
  const body = usesProxy ? sanitizedHtml.replaceAll(PROXY_URL_SCHEME, proxy) : sanitizedHtml;
  const csp = readerCsp(usesProxy ? originOf(proxy) : null);
  return `<!doctype html><html ${parentAttribute(parent)}><head>${frameHead(csp)}<style>${css.replaceAll("</", "<\\/")}</style></head><body>${body}</body></html>`;
}

/** The root's attribute naming the frame script's parent origin. */
function parentAttribute(parent: string): string {
  return `${FRAME_PARENT_ATTRIBUTE}="${attributeValue(parent)}"`;
}

/** What a frame document's head starts with: charset, its policy, no referrer, the frame script. */
function frameHead(csp: string): string {
  return `<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><meta name="referrer" content="no-referrer"><script>${FRAME_SCRIPT}</script>`;
}

/**
 * A whole document of Nail's own (the composer's preview, R8: the core's
 * `RenderPreview`) made a frame document: the reader's policy and the frame
 * script go first in its head and its root names `parent`, so the frame
 * reports its height like a mail frame. Nothing remote loads.
 */
export function framedDocument(html: string, parent: string = window.location.origin): string {
  const head = /<head(\s[^>]*)?>/i;
  const root = /<html(\s[^>]*)?>/i;
  if (!head.test(html) || !root.test(html)) {
    return `<!doctype html><html ${parentAttribute(parent)}><head>${frameHead(READER_CSP)}</head><body>${html}</body></html>`;
  }
  return html
    .replace(root, (tag) => `${tag.slice(0, -1)} ${parentAttribute(parent)}>`)
    .replace(head, (tag) => `${tag}${frameHead(READER_CSP)}`);
}
