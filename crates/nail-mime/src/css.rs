//! Style sheets of HTML mail (P1 WP190).
//!
//! Almost every designed mail (newsletters, Outlook and Gmail HTML) styles
//! itself with `<style>` blocks and classes. The reader shows a message as a
//! document of its own (a sandboxed frame without scripts), so the mail's
//! rules cannot reach the app; they still must not load anything or break
//! out of their `<style>` element. [`sanitize_stylesheet`] keeps what is
//! safe, rule by rule:
//!
//! * comments and the `<!--` / `-->` markers are removed first, so nothing
//!   can be hidden in them (`ur/**/l(` is read as `url(`);
//! * qualified rules keep their selector when it has no `\`, `<`, braces or
//!   `url(`; their declarations pass the same filter as inline `style`
//!   attributes (`crate::sanitize::filter_declarations`: remote `url()`
//!   counted and removed or proxied, `cid:` resolved, no `expression`,
//!   `behavior`, `-moz-binding`, escapes, `position: fixed`);
//! * `@media` and `@supports` blocks are kept (three levels at most) with
//!   their inner rules filtered the same way;
//! * `@font-face` rules (ADR 0276) keep only the descriptors in
//!   [`FONT_DESCRIPTORS`]; their `src` keeps only `url(...)` sources (with
//!   `format(...)` / `tech(...)` hints): remote ones are counted as remote
//!   web fonts and removed or proxied like images, `cid:` ones resolve like
//!   images, `data:` ones must be fonts; `local(...)` is dropped (it would
//!   probe the installed fonts). A rule without a family or a source left is
//!   dropped;
//! * every other at-rule is dropped: `@import`, `@keyframes`, `@charset`,
//!   `@namespace`, `@page`, `@layer`, …;
//! * rules nested inside a declaration block (CSS nesting) are dropped;
//! * the result never contains `<`, so it cannot end its `<style>` element.

use std::borrow::Cow;

use crate::sanitize::{
    Context, UrlKind, classify_url, filter_declarations, split_outside, unsafe_declaration,
};

/// The most style sheet text read from one message (all blocks together).
pub(crate) const MAX_STYLESHEET_BYTES: usize = 256 * 1024;

/// How deep `@media` / `@supports` blocks may nest.
const MAX_DEPTH: usize = 3;

/// At-rules whose block holds rules that are kept (filtered).
const NESTED_AT_RULES: &[&str] = &["media", "supports"];

/// The descriptors a kept `@font-face` rule may have.
const FONT_DESCRIPTORS: &[&str] = &[
    "font-family",
    "src",
    "font-weight",
    "font-style",
    "font-stretch",
    "font-display",
    "unicode-range",
];

/// `data:` URLs a font source may be (lower-cased, without whitespace).
const DATA_FONT_PREFIXES: &[&str] = &[
    "data:font/",
    "data:application/font-",
    "data:application/x-font-",
    "data:application/vnd.ms-opentype",
    "data:application/octet-stream",
];

/// Hints that may follow a font source's `url(...)`; they load nothing.
const SOURCE_HINTS: &[&str] = &["format(", "tech("];

/// Words that never appear in a kept selector or at-rule prelude.
const FORBIDDEN_PRELUDE: &[&str] = &[
    "url(",
    "expression",
    "javascript:",
    "vbscript:",
    "image-set(",
];

/// The safe part of a mail's style sheet `css` (see the module docs).
pub(crate) fn sanitize_stylesheet(css: &str, ctx: &Context) -> String {
    let css = strip_comments(truncate(css, MAX_STYLESHEET_BYTES));
    let mut out = String::new();
    rules(&css, ctx, 0, &mut out);
    // Belt and braces: nothing can close the `<style>` element.
    out.retain(|c| c != '<');
    out
}

/// `text` cut to at most `max` bytes at a character boundary.
pub(crate) fn truncate(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let end = text.floor_char_boundary(max);
    &text[..end]
}

/// Removes `/* … */` comments (an unterminated one ends the sheet) and the
/// HTML comment markers mail wraps its styles in.
fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => {
                // Removed without a trace: what is left is what gets
                // checked (`ur/**/l(` is checked as `url(`).
                rest = &rest[start + 2 + end + 2..];
            }
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.replace("<!--", " ").replace("-->", " ")
}

/// Appends the kept rules of `css` to `out`.
fn rules(css: &str, ctx: &Context, depth: usize, out: &mut String) {
    let bytes = css.as_bytes();
    let mut pos = 0;
    while pos < css.len() {
        let Some((stop, found)) = scan(bytes, pos) else {
            break;
        };
        if found != b'{' {
            // A statement at-rule (`@import …;`), a stray `}` or garbage.
            pos = stop + 1;
            continue;
        }
        let end = block_end(bytes, stop + 1);
        let prelude = css[pos..stop].trim();
        let block = &css[stop + 1..end];
        pos = end + 1;
        if let Some(at) = prelude.strip_prefix('@') {
            if at.eq_ignore_ascii_case("font-face") {
                if let Some(rule) = font_face(block, ctx) {
                    out.push_str(&rule);
                }
                continue;
            }
            let name = at
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>()
                .to_ascii_lowercase();
            if depth < MAX_DEPTH
                && NESTED_AT_RULES.contains(&name.as_str())
                && safe_prelude(prelude)
            {
                let mut inner = String::new();
                rules(block, ctx, depth + 1, &mut inner);
                if !inner.is_empty() {
                    out.push_str(prelude);
                    out.push_str(" {\n");
                    out.push_str(&inner);
                    out.push_str("}\n");
                }
            }
            continue;
        }
        if !safe_prelude(prelude) || block.contains('{') {
            continue;
        }
        let declarations = filter_declarations(block, ctx);
        if declarations.is_empty() {
            continue;
        }
        out.push_str(prelude);
        out.push_str(" { ");
        out.push_str(&declarations.join("; "));
        out.push_str(" }\n");
    }
}

/// The kept form of an `@font-face` rule's `block` (see the module docs),
/// `None` to drop the rule.
fn font_face(block: &str, ctx: &Context) -> Option<String> {
    if block.contains('{') {
        return None;
    }
    let descriptors: Vec<(String, &str)> = split_outside(block, b';')
        .into_iter()
        .filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            let safe = FONT_DESCRIPTORS.contains(&name.as_str())
                && !value.is_empty()
                && !unsafe_declaration(&value.to_ascii_lowercase())
                && (name == "src" || !value.contains(['(', ')']));
            safe.then_some((name, value))
        })
        .collect();
    let has = |wanted: &str| descriptors.iter().any(|(name, _)| name == wanted);
    if !has("font-family") || !has("src") {
        return None;
    }
    let mut kept = Vec::with_capacity(descriptors.len());
    let mut has_source = false;
    for (name, value) in descriptors {
        let value = if name == "src" {
            let Some(sources) = font_sources(value, ctx) else {
                continue;
            };
            has_source = true;
            sources
        } else {
            value.to_owned()
        };
        kept.push(format!("{name}: {value}"));
    }
    has_source.then(|| format!("@font-face {{ {} }}\n", kept.join("; ")))
}

/// The kept sources of an `@font-face` `src` value, `None` when none is
/// left: `url(...)` sources resolved (remote ones counted as web fonts and
/// proxied or removed), with their hints; everything else dropped.
fn font_sources(value: &str, ctx: &Context) -> Option<String> {
    let mut kept = Vec::new();
    for source in split_outside(value, b',') {
        let source = source.trim();
        if !source
            .get(..4)
            .is_some_and(|f| f.eq_ignore_ascii_case("url("))
        {
            // `local(...)` and anything else.
            continue;
        }
        let Some(close) = source.find(')') else {
            continue;
        };
        let hints = source[close + 1..].trim();
        if !valid_hints(hints) {
            continue;
        }
        let url = source[4..close]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim();
        let resolved = match classify_url(url) {
            UrlKind::Remote => ctx.replace_font(url),
            UrlKind::Cid => ctx.cid(url).map(Cow::into_owned),
            UrlKind::DataImage | UrlKind::Link | UrlKind::Other => data_font(url),
        };
        let Some(resolved) = resolved.filter(|u| !u.contains(['"', '\'', '\\', '(', ')', '<']))
        else {
            continue;
        };
        let space = if hints.is_empty() { "" } else { " " };
        kept.push(format!("url(\"{resolved}\"){space}{hints}"));
    }
    (!kept.is_empty()).then(|| kept.join(", "))
}

/// Whether `hints` is a run of `format(...)` / `tech(...)` with plain
/// arguments (names, strings, commas).
fn valid_hints(hints: &str) -> bool {
    let mut rest = hints.trim_start();
    while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        let Some(hint) = SOURCE_HINTS.iter().find(|h| lower.starts_with(*h)) else {
            return false;
        };
        let after = &rest[hint.len()..];
        let Some(close) = after.find(')') else {
            return false;
        };
        let plain = after[..close].chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '"' | '\'' | '-' | '_' | '.')
        });
        if !plain {
            return false;
        }
        rest = after[close + 1..].trim_start();
    }
    true
}

/// A `data:` font URL without whitespace, `None` for anything else.
fn data_font(url: &str) -> Option<String> {
    let compact: String = url
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect();
    let lower = compact.to_ascii_lowercase();
    DATA_FONT_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        .then_some(compact)
}

/// Whether a selector list or at-rule prelude may be kept.
fn safe_prelude(prelude: &str) -> bool {
    if prelude.is_empty() || prelude.len() > 4096 || prelude.contains(['\\', '<', '{', '}', ';']) {
        return false;
    }
    let lower = prelude.to_ascii_lowercase();
    !FORBIDDEN_PRELUDE.iter().any(|word| lower.contains(word))
}

/// The bytes of CSS text outside quoted strings from `start`, as
/// `(index, byte)`: quotes and string contents are skipped, as is the byte
/// after a `\` (inside strings always, outside them with `escapes`).
pub(crate) fn outside_strings(
    bytes: &[u8],
    start: usize,
    escapes: bool,
) -> impl Iterator<Item = (usize, u8)> + '_ {
    let mut quote: Option<u8> = None;
    let mut i = start;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            let (at, b) = (i, bytes[i]);
            i += 1;
            match quote {
                Some(q) => {
                    if b == b'\\' {
                        i += 1;
                    } else if b == q {
                        quote = None;
                    }
                }
                None => match b {
                    b'"' | b'\'' => quote = Some(b),
                    b'\\' if escapes => i += 1,
                    _ => return Some((at, b)),
                },
            }
        }
        None
    })
}

/// The first `{`, `;` or `}` at or after `pos` outside strings and
/// parentheses, with the byte found.
fn scan(bytes: &[u8], pos: usize) -> Option<(usize, u8)> {
    let mut parens = 0usize;
    for (i, b) in outside_strings(bytes, pos, true) {
        match b {
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'{' | b';' | b'}' if parens == 0 => return Some((i, b)),
            _ => {}
        }
    }
    None
}

/// The index of the `}` closing the block whose content starts at `start`
/// (the end of the text for an unterminated block, as CSS reads it).
fn block_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 1usize;
    for (i, b) in outside_strings(bytes, start, true) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitize::{Context, InlineImages};
    use std::sync::Arc;

    #[test]
    fn scanning_skips_strings_and_escapes() {
        let text = br#"a"x;\"y;"\;b;c"#;
        let seen: Vec<u8> = outside_strings(text, 0, true).map(|(_, b)| b).collect();
        assert_eq!(seen, b"ab;c");
        let raw: Vec<u8> = outside_strings(text, 0, false).map(|(_, b)| b).collect();
        assert_eq!(raw, br"a\;b;c");
        assert_eq!(scan(b"x(;);{", 0), Some((4, b';')));
        assert_eq!(block_end(b"a{b}c}d", 0), 5);
        assert_eq!(block_end(b"a{b", 0), 3);
    }

    fn sheet(css: &str) -> (String, Arc<Context>) {
        let ctx = Arc::new(Context::document(None, InlineImages::default()));
        (sanitize_stylesheet(css, &ctx), ctx)
    }

    /// [`sheet`] of a message whose remote content is allowed: each remote
    /// URL becomes `nail-proxy:<its length>`.
    fn allowed_sheet(css: &str) -> (String, Arc<Context>) {
        let rewriter: crate::ProxyRewriter =
            Arc::new(|url: &str| Some(format!("nail-proxy:{}", url.len())));
        let ctx = Arc::new(Context::document(Some(rewriter), InlineImages::default()));
        (sanitize_stylesheet(css, &ctx), ctx)
    }

    #[test]
    fn keeps_ordinary_rules() {
        let (out, ctx) = sheet(
            ".hero { background-color: #0b7285; color: #ffffff; padding: 24px }\n\
             body { margin: 0; background: #f4f4f4 }\ntable.card td.x > a:hover { color: red; }",
        );
        assert_eq!(
            out,
            ".hero { background-color: #0b7285; color: #ffffff; padding: 24px }\n\
             body { margin: 0; background: #f4f4f4 }\n\
             table.card td.x > a:hover { color: red }\n"
        );
        assert_eq!(ctx.remote_count(), 0);
    }

    #[test]
    fn keeps_media_and_supports_blocks() {
        let (out, _) = sheet(
            "@media screen and (max-width: 600px) { .col { width: 100% !important } @supports (display: grid) { .g { display: grid } } }",
        );
        assert_eq!(
            out,
            "@media screen and (max-width: 600px) {\n.col { width: 100% !important }\n\
             @supports (display: grid) {\n.g { display: grid }\n}\n}\n"
        );
    }

    #[test]
    fn drops_loading_and_unknown_at_rules() {
        let (out, _) = sheet(
            "@import url(https://x.example/a.css); @import 'b.css';\n\
             @font-face { font-family: X; src: url(https://x.example/f.woff2) }\n\
             @keyframes spin { from { transform: none } to { transform: rotate(1turn) } }\n\
             @charset \"utf-8\"; @namespace svg url(http://www.w3.org/2000/svg);\n\
             p { color: blue }",
        );
        assert_eq!(out, "p { color: blue }\n");
    }

    #[test]
    fn font_faces_lose_remote_sources_while_blocked() {
        let (out, ctx) = sheet(
            "@font-face { font-family: 'Shop Sans'; src: local('Shop Sans'), url(https://fonts.example/shop.woff2) format('woff2'), url(//fonts.example/shop.woff) format(\"woff\"); font-weight: 400; font-display: swap }\n\
             @font-face { font-family: Inline; src: url(data:font/woff2;base64,d09GMgAB) format('woff2'); size-adjust: 90% }\n\
             p { font-family: 'Shop Sans', Arial }",
        );
        assert_eq!(
            out,
            "@font-face { font-family: Inline; src: url(\"data:font/woff2;base64,d09GMgAB\") format('woff2') }\n\
             p { font-family: 'Shop Sans', Arial }\n"
        );
        assert!(!out.contains("fonts.example"), "{out}");
        assert_eq!(ctx.remote_count(), 2);
        assert_eq!(ctx.font_count(), 2);
        assert!(ctx.blocked());
    }

    #[test]
    fn font_faces_load_through_the_proxy_when_allowed() {
        let (out, ctx) = allowed_sheet(
            "@media screen { @font-face { font-family: \"Shop Sans\"; src: local(Shop), url('https://fonts.example/s.woff2') format(\"woff2\") tech(variations), url(https://fonts.example/s.ttf); font-weight: 100 900; font-style: normal; font-stretch: 100%; unicode-range: U+0000-00FF, U+0131; ascent-override: 90% } }",
        );
        assert_eq!(
            out,
            "@media screen {\n@font-face { font-family: \"Shop Sans\"; src: url(\"nail-proxy:29\") format(\"woff2\") tech(variations), url(\"nail-proxy:27\"); font-weight: 100 900; font-style: normal; font-stretch: 100%; unicode-range: U+0000-00FF, U+0131 }\n}\n"
        );
        assert_eq!(ctx.font_count(), 2);
        assert!(!ctx.blocked());
    }

    #[test]
    fn font_sources_resolve_inline_parts() {
        let mut images = InlineImages::default();
        images.insert("font@x", "data:font/ttf;base64,AAEAAA".to_owned());
        let ctx = Arc::new(Context::document(None, images));
        let out = sanitize_stylesheet(
            "@font-face { font-family: A; src: url(cid:font@x) format('truetype'), url(cid:missing@x) }",
            &ctx,
        );
        assert_eq!(
            out,
            "@font-face { font-family: A; src: url(\"data:font/ttf;base64,AAEAAA\") format('truetype') }\n"
        );
        assert_eq!(ctx.remote_count(), 0);
    }

    #[test]
    fn odd_or_malformed_font_faces_are_dropped() {
        for css in [
            "@font-face { src: url(data:font/woff2;base64,AA) }",
            "@font-face { font-family: A }",
            "@font-face { font-family: A; src: local(A) }",
            "@font-face { font-family: A; src: url(javascript:alert(1)) }",
            "@font-face { font-family: A; src: url(data:image/svg+xml;base64,AA) }",
            "@font-face { font-family: A; src: url(data:text/html;base64,AA) }",
            "@font-face { font-family: A; src: url(data:font/woff2;base64,AA) format(url(https://t.example/x)) }",
            "@font-face { font-family: A; src: url(data:font/woff2;base64,AA) format('woff2') evil }",
            "@font-face { font-family: A; src: url(data:font/woff2;base64,AA; }",
            "@font-face { font-family: A; src: url(\"data:font/woff2;base64,A)A\") }",
            "@font-face { font-family: A; src: url(data:font/woff2;base64,AA); .x { color: red } }",
            "@font-face x { font-family: A; src: url(data:font/woff2;base64,AA) }",
            "@font-face { font-family: expression(alert(1)); src: url(data:font/woff2;base64,AA) }",
            "@font-face { font-family: \"A; src: url(data:font/woff2;base64,AA) }",
            "@font-face { font-family: A; src: url(data:font/woff2;base64,A\\41) }",
            "@font-face",
            "@font-face {",
            "@font-face { font-family: A; src: url(",
        ] {
            let (out, _) = sheet(css);
            assert_eq!(out, "", "{css}");
        }
        let (out, ctx) = sheet(
            "@font-face { font-family: A; src: url(https://t.example/a.woff2) format(url(x)), url(data:font/woff2;base64,AA) }",
        );
        assert_eq!(
            out,
            "@font-face { font-family: A; src: url(\"data:font/woff2;base64,AA\") }\n"
        );
        assert_eq!(
            ctx.remote_count(),
            0,
            "a source with bad hints is never fetched"
        );
        // A `font-family` descriptor with a function or a `src` with a
        // value it may not hold is dropped, not the whole rule.
        let (out, _) = sheet(
            "@font-face { font-family: A; font-weight: calc(400); src: url(data:font/woff2;base64,AA) }",
        );
        assert_eq!(
            out,
            "@font-face { font-family: A; src: url(\"data:font/woff2;base64,AA\") }\n"
        );
    }

    #[test]
    fn remote_urls_are_counted_and_removed() {
        let (out, ctx) = sheet(
            ".a { background: url(https://t.example/bg.png); color: red } .b { background-image: url('//t.example/x.gif') }",
        );
        assert_eq!(out, ".a { color: red }\n");
        assert_eq!(ctx.remote_count(), 2);
        assert!(ctx.blocked());
    }

    #[test]
    fn remote_urls_are_proxied_when_allowed() {
        let (out, ctx) = allowed_sheet(".a { background: url(https://t.example/bg.png) }");
        assert_eq!(out, ".a { background: url(\"nail-proxy:24\") }\n");
        assert!(!ctx.blocked());
    }

    #[test]
    fn cid_urls_resolve_to_inline_images() {
        let mut images = InlineImages::default();
        images.insert("bg@x", "data:image/png;base64,AAAA".to_owned());
        let ctx = Arc::new(Context::document(None, images));
        let out = sanitize_stylesheet(
            ".a { background: url(cid:bg@x) } .b { background: url(cid:missing@x); color: red }",
            &ctx,
        );
        assert_eq!(
            out,
            ".a { background: url(\"data:image/png;base64,AAAA\") }\n.b { color: red }\n"
        );
    }

    #[test]
    fn dangerous_declarations_and_selectors_are_dropped() {
        let (out, _) = sheet(
            "p { width: expression(alert(1)); color: red }\n\
             .x { behavior: url(x.htc) } .y { -moz-binding: url(x.xml#a) }\n\
             .z { position: fixed; top: 0 } .w { position : FIXED }\n\
             a[href^=\"https\"]::after { content: \"https://bank.example\" }\n\
             .e\\31 { color: red } .f { color: r\\65 d }\n\
             div:has(> url(x)) { color: red }\n\
             .v { background: url(javascript:alert(1)) }",
        );
        assert_eq!(out, "p { color: red }\n.z { top: 0 }\n");
    }

    #[test]
    fn comments_cannot_hide_anything() {
        let (out, ctx) = sheet(
            "<!-- .a { color: red } /* .hidden { x: y } */ .b { background: ur/**/l(https://t.example/a.png) } -->",
        );
        assert_eq!(out, ".a { color: red }\n");
        assert_eq!(ctx.remote_count(), 1);
        let (out, _) = sheet(".a { color: red } /* unterminated .b { color: blue }");
        assert_eq!(out, ".a { color: red }\n");
    }

    #[test]
    fn nothing_closes_the_style_element() {
        let (out, _) = sheet(
            "p { color: red } </style><script>alert(1)</script> .x { font-family: \"</style>\" } .y[title=\"<b>\"] { color: blue }",
        );
        assert!(!out.contains('<'), "{out}");
        assert!(out.contains("p { color: red }"));
    }

    #[test]
    fn nested_rules_and_garbage_are_dropped() {
        let (out, _) = sheet(".a { color: red; .b { color: blue } } } ; .c { color: green }");
        assert_eq!(out, ".c { color: green }\n");
        for garbage in [
            "",
            "{",
            "}",
            "@",
            "@media",
            "@media {",
            "a {",
            "a { b",
            "\"",
            "'{'",
            "(((",
            "@media x { @media y { @media z { @media w { p { color: red } } } } }",
        ] {
            drop(sheet(garbage));
        }
        let (out, _) =
            sheet("@media a { @media b { @media c { @media d { p { color: red } } } } }");
        assert_eq!(out, "");
    }

    #[test]
    fn strings_with_braces_and_semicolons_stay_in_their_rule() {
        let (out, _) = sheet(".q { font-family: \"A;B\", 'C D'; color: red } .r { color: blue }");
        assert_eq!(
            out,
            ".q { font-family: \"A;B\", 'C D'; color: red }\n.r { color: blue }\n"
        );
        // A brace, even inside a string, drops the declaration (P1 review:
        // the same filter guards the `<body style>` rule); the rules stay.
        let (out, _) = sheet(".q { font-family: 'C}D'; color: red } .r { color: blue }");
        assert_eq!(out, ".q { color: red }\n.r { color: blue }\n");
    }

    #[test]
    fn long_sheets_are_cut_at_a_character_boundary() {
        assert_eq!(truncate("ab€", 3), "ab");
        assert_eq!(truncate("ab€", 5), "ab€");
        let big = format!("p {{ color: red }}\n{}", "é".repeat(MAX_STYLESHEET_BYTES));
        let (out, _) = sheet(&big);
        assert!(out.starts_with("p { color: red }"));
    }
}
