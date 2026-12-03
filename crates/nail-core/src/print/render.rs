//! The print body of HTML mail (R12, ADR 0272): the HTML the reader shows,
//! made self-contained for the print view.
//!
//! The reader's HTML ([`nail_api::MessageBody::reader_html`], else
//! `sanitized_html`) is already sanitized (no scripts, forms, handlers,
//! `<base>`, `<meta>`, `<link>`; style sheets filtered) and has its inline
//! (`cid:`) images embedded as `data:` URLs. What it may still reference
//! are the remote resources the user allowed for the message: signed
//! `nail-proxy:` URLs ([`nail_api::remote_content::PROXY_URL_SCHEME`]).
//! The print body replaces each one with a `data:` URL of what the proxy
//! fetched — only when the job asks for remote images — or removes it.
//!
//! [`MAX_PRINT_EMBED_BYTES`] bounds what one body embeds (decoded bytes):
//! inline images first, in document order, then remote resources in
//! document order; what does not fit is removed and counted in
//! [`nail_api::print::PrintMessage::left_out`], like everything removed
//! for another reason.
//!
//! The scanning works on the sanitizer's output, where every URL sits in a
//! double-quoted attribute or a CSS `url("…")`. A `nail-proxy:` text that
//! is no token signed for this message (the mail's own text) is left alone.

use std::collections::HashMap;
use std::ops::Range;

use base64::Engine as _;
use nail_api::print::MAX_PRINT_EMBED_BYTES;
use nail_api::remote_content::PROXY_URL_SCHEME;

/// One URL found in the reader's HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reference {
    /// An embedded `data:` URL and its decoded size.
    Data { range: Range<usize>, bytes: u64 },
    /// A `nail-proxy:` URL and its token (without the scheme).
    Proxy { range: Range<usize>, token: String },
}

impl Reference {
    fn range(&self) -> &Range<usize> {
        match self {
            Self::Data { range, .. } | Self::Proxy { range, .. } => range,
        }
    }
}

/// Whether `c` belongs to a proxy token (base64url and the `.` separator).
fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Decoded size of a `data:` URL's payload.
fn data_bytes(url: &str) -> u64 {
    let payload = url.split_once(',').map_or("", |(_, p)| p);
    let len = u64::try_from(payload.len()).unwrap_or(u64::MAX);
    if url
        .split_once(',')
        .is_some_and(|(meta, _)| meta.ends_with(";base64"))
    {
        len.saturating_mul(3) / 4
    } else {
        len
    }
}

/// Every `data:` URL (in a quoted attribute or CSS `url(…)`) and every
/// `nail-proxy:` URL of `html`, in document order.
pub(crate) fn references(html: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for (start, _) in html.match_indices(PROXY_URL_SCHEME) {
        let rest = &html[start + PROXY_URL_SCHEME.len()..];
        let len = rest.find(|c: char| !token_char(c)).unwrap_or(rest.len());
        if len > 0 {
            found.push(Reference::Proxy {
                range: start..start + PROXY_URL_SCHEME.len() + len,
                token: rest[..len].to_owned(),
            });
        }
    }
    for (start, _) in html.match_indices("data:") {
        let before = &html[..start];
        // In a `style` attribute the quotes of `url("…")` are escaped.
        let close = if before.ends_with("&quot;") || before.ends_with("&#39;") {
            '&'
        } else {
            match before.chars().next_back() {
                Some('"') => '"',
                Some('\'') => '\'',
                Some('(') => ')',
                _ => continue,
            }
        };
        let rest = &html[start..];
        let Some(len) = rest.find([close, '"']) else {
            continue;
        };
        found.push(Reference::Data {
            range: start..start + len,
            bytes: data_bytes(&rest[..len]),
        });
    }
    found.sort_by_key(|r| r.range().start);
    found
}

/// What the proxy delivered for a token: `(content type, bytes)`.
pub(crate) type Delivered = (String, Vec<u8>);

/// The plan for one body: which proxy tokens to fetch (in order) and how
/// much of the budget the inline images leave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    references: Vec<Reference>,
    /// Indexes (into `references`) of the inline images that fit.
    kept_data: Vec<usize>,
    /// Bytes left for remote resources.
    pub(crate) remaining: u64,
    /// The distinct tokens signed for this message, in document order.
    pub(crate) tokens: Vec<String>,
}

/// Plans `html`: inline images are kept in document order while they fit
/// into [`MAX_PRINT_EMBED_BYTES`]; `ours` tells the tokens signed for this
/// message from text that only looks like one.
pub(crate) fn plan(html: &str, ours: impl Fn(&str) -> bool) -> Plan {
    let references: Vec<Reference> = references(html)
        .into_iter()
        .filter(|r| match r {
            Reference::Proxy { token, .. } => ours(token),
            Reference::Data { .. } => true,
        })
        .collect();
    let mut remaining = MAX_PRINT_EMBED_BYTES;
    let mut kept_data = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    for (index, reference) in references.iter().enumerate() {
        match reference {
            Reference::Data { bytes, .. } => {
                if *bytes <= remaining {
                    remaining -= bytes;
                    kept_data.push(index);
                }
            }
            Reference::Proxy { token, .. } => {
                if !tokens.contains(token) {
                    tokens.push(token.clone());
                }
            }
        }
    }
    Plan {
        references,
        kept_data,
        remaining,
        tokens,
    }
}

/// The finished body and what it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Embedded {
    pub(crate) html: String,
    pub(crate) left_out: u32,
}

/// Applies `plan` to `html`: every proxy URL becomes the `data:` URL of
/// what was `delivered` for its token while the budget lasts (each
/// occurrence counts), everything else that cannot stay is removed.
pub(crate) fn apply(html: &str, plan: &Plan, delivered: &HashMap<String, Delivered>) -> Embedded {
    let engine = base64::engine::general_purpose::STANDARD;
    let mut remaining = plan.remaining;
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    let mut left_out = 0u32;
    let mut urls: HashMap<&str, String> = HashMap::new();
    for (index, reference) in plan.references.iter().enumerate() {
        let range = reference.range();
        out.push_str(&html[at..range.start]);
        at = range.end;
        match reference {
            Reference::Data { .. } if plan.kept_data.contains(&index) => {
                out.push_str(&html[range.clone()]);
            }
            Reference::Data { .. } => left_out = left_out.saturating_add(1),
            Reference::Proxy { token, .. } => {
                let fits = delivered.get(token).filter(|(_, body)| {
                    u64::try_from(body.len()).is_ok_and(|len| len <= remaining)
                });
                match fits {
                    Some((content_type, body)) => {
                        remaining -= u64::try_from(body.len()).unwrap_or(u64::MAX);
                        let url = urls.entry(token.as_str()).or_insert_with(|| {
                            format!("data:{content_type};base64,{}", engine.encode(body))
                        });
                        out.push_str(url);
                    }
                    None => left_out = left_out.saturating_add(1),
                }
            }
        }
    }
    out.push_str(&html[at..]);
    Embedded {
        html: out,
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn proxy(token: &str) -> String {
        format!("{PROXY_URL_SCHEME}{token}")
    }

    #[test]
    fn finds_data_and_proxy_urls_in_document_order() {
        let html = format!(
            "<p style=\"background-image: url(&quot;x&quot;)\">data: words</p>\
             <img src=\"{}\"><img src=\"data:image/png;base64,AAAA\">\
             <div style=\"background: url(data:image/gif;base64,AAAAAAAA)\"></div>\
             <td style=\"background-image: url(&quot;data:image/png;base64,AAAAAAAAAAAA&quot;)\"></td>",
            proxy("abc.def")
        );
        let found = references(&html);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(matches!(&found[0], Reference::Proxy { token, .. } if token == "abc.def"));
        assert!(matches!(found[1], Reference::Data { bytes: 3, .. }));
        assert!(matches!(found[2], Reference::Data { bytes: 6, .. }));
        assert!(matches!(found[3], Reference::Data { bytes: 9, .. }));
        assert!(html[found[3].range().clone()].ends_with("AAAA"));
        // The text "data: words" is no URL.
        assert!(
            found
                .iter()
                .all(|r| !html[r.range().clone()].contains("words"))
        );
    }

    #[test]
    fn data_sizes_are_decoded_sizes() {
        assert_eq!(data_bytes("data:image/png;base64,AAAAAAAA"), 6);
        assert_eq!(data_bytes("data:text/plain,hello"), 5);
        assert_eq!(data_bytes("data:"), 0);
    }

    #[test]
    fn allowed_remote_images_become_data_urls() {
        let html = format!(
            "<img src=\"{}\"><img src=\"{}\"><img src=\"{}\">",
            proxy("one.sig"),
            proxy("two.sig"),
            proxy("one.sig")
        );
        let plan = plan(&html, |_| true);
        assert_eq!(
            plan.tokens,
            vec!["one.sig".to_owned(), "two.sig".to_owned()]
        );
        let mut delivered = HashMap::new();
        delivered.insert(
            "one.sig".to_owned(),
            ("image/png".to_owned(), vec![1, 2, 3]),
        );
        // "two.sig" failed to load.
        let embedded = apply(&html, &plan, &delivered);
        assert_eq!(
            embedded.html,
            "<img src=\"data:image/png;base64,AQID\"><img src=\"\"><img src=\"data:image/png;base64,AQID\">"
        );
        assert_eq!(embedded.left_out, 1);
        assert!(!embedded.html.contains(PROXY_URL_SCHEME));
    }

    #[test]
    fn without_remote_images_every_proxy_url_is_removed() {
        let html = format!(
            "<td style=\"background-image: url(&quot;{}&quot;)\"><img src=\"{}\"></td>",
            proxy("a.b"),
            proxy("c.d")
        );
        let embedded = apply(&html, &plan(&html, |_| true), &HashMap::new());
        assert_eq!(
            embedded.html,
            "<td style=\"background-image: url(&quot;&quot;)\"><img src=\"\"></td>"
        );
        assert_eq!(embedded.left_out, 2);
    }

    #[test]
    fn text_that_only_looks_like_a_token_stays() {
        let html = format!("<p>See {} in the docs</p>", proxy("forged.token"));
        let plan = plan(&html, |t| t == "real.token");
        assert_eq!(plan.tokens, Vec::<String>::new());
        let embedded = apply(&html, &plan, &HashMap::new());
        assert_eq!(embedded.html, html);
        assert_eq!(embedded.left_out, 0);
    }

    #[test]
    fn the_budget_keeps_inline_images_first_and_counts_each_occurrence() {
        let budget = usize::try_from(MAX_PRINT_EMBED_BYTES).unwrap();
        // An inline image that takes all but 10 bytes of the budget.
        let big = "A".repeat((budget - 10) / 3 * 4);
        let html = format!(
            "<img src=\"data:image/png;base64,{big}\"><img src=\"{}\"><img src=\"{}\"><img src=\"data:image/png;base64,AAAAAAAAAAAAAAAA\">",
            proxy("small.sig"),
            proxy("small.sig"),
        );
        let plan = plan(&html, |_| true);
        assert_eq!(plan.remaining, 10);
        let mut delivered = HashMap::new();
        delivered.insert("small.sig".to_owned(), ("image/gif".to_owned(), vec![0; 6]));
        let embedded = apply(&html, &plan, &delivered);
        // The second inline image (12 bytes) does not fit; the first copy
        // of the remote one (6 bytes) does, the second (6 more) does not.
        assert_eq!(embedded.left_out, 2);
        assert_eq!(embedded.html.matches("data:image/gif;base64,").count(), 1);
        assert!(embedded.html.contains(&big));
        assert!(
            embedded.html.ends_with("<img src=\"\">"),
            "the last image is removed"
        );
    }
}
