//! `text/plain; format=flowed` (RFC 3676): the decoder the reader's text goes
//! through, and the facts the `nail-compose` encoder shares with it.
//!
//! A flowed line ends in a space (a *soft* line break): it continues on the
//! next line of the same quote depth. Every other line is *fixed* and keeps
//! its break. Quote marks (`>`) start a line; after them (or at the start of
//! an unquoted line) one space is *stuffing*, added by the sender so a line
//! that starts with a space, `>` or `From ` survives transport, and removed
//! by the receiver. The signature separator `-- ` is always fixed. With
//! `DelSp=yes` the space of a soft break was added by the sender and is
//! removed when the lines are joined (RFC 3676 §4.2).
//!
//! Decoded text has one line per paragraph; a quoted paragraph starts with
//! its quote marks and one space ([`quote_prefix`]), the form the encoder
//! writes and the reply quoting reads.

/// The signature separator: dash dash space, always a fixed line.
pub const SIGNATURE_SEPARATOR: &str = "-- ";

/// The quote depth of a flowed line: the number of `>` it starts with.
pub fn quote_depth(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b'>').count()
}

/// The prefix of a line at quote `depth`: the `>` marks and one space, or
/// nothing for an unquoted line.
pub fn quote_prefix(depth: usize) -> String {
    if depth == 0 {
        String::new()
    } else {
        format!("{} ", ">".repeat(depth))
    }
}

/// Whether an unquoted line must be space-stuffed: it starts with a space,
/// a `>` (it would read as a quote) or `From ` (transports may mangle it).
pub fn needs_stuffing(line: &str) -> bool {
    line.starts_with(' ') || line.starts_with('>') || line.starts_with("From ")
}

/// Whether a `Content-Type` with these `format` and `delsp` parameters is
/// flowed text, and if so whether `DelSp=yes` applies: `None` for fixed
/// text.
pub fn flowed_params(format: Option<&str>, delsp: Option<&str>) -> Option<DelSp> {
    format
        .is_some_and(|f| f.trim().eq_ignore_ascii_case("flowed"))
        .then(|| DelSp(delsp.is_some_and(|d| d.trim().eq_ignore_ascii_case("yes"))))
}

/// `DelSp=yes`: the space of a soft break is removed when joining.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DelSp(pub bool);

/// One line of flowed text, split into its parts.
struct Line<'a> {
    depth: usize,
    /// Without quote marks, stuffing and (for a soft line) the soft-break
    /// space when `DelSp=yes`.
    content: &'a str,
    soft: bool,
}

fn split_line(raw: &str, del_sp: DelSp) -> Line<'_> {
    let depth = quote_depth(raw);
    let rest = &raw[depth..];
    let unstuffed = rest.strip_prefix(' ').unwrap_or(rest);
    let soft = unstuffed != SIGNATURE_SEPARATOR && unstuffed.ends_with(' ');
    let content = if soft && del_sp.0 {
        &unstuffed[..unstuffed.len() - 1]
    } else {
        unstuffed
    };
    Line {
        depth,
        content,
        soft,
    }
}

/// Decodes flowed text (LF or CRLF line ends) into LF-separated lines:
/// soft breaks are joined within one quote depth, fixed lines keep their
/// breaks, stuffing is removed and quoted lines carry [`quote_prefix`].
pub fn decode_flowed(text: &str, del_sp: DelSp) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    // The depth of the paragraph a soft line left open.
    let mut open: Option<usize> = None;
    for raw in text.split('\n') {
        let line = split_line(raw.strip_suffix('\r').unwrap_or(raw), del_sp);
        match paragraphs.last_mut() {
            // A soft line continues on the next line of its depth; before a
            // change of depth it counts as fixed (RFC 3676 §4.5).
            Some(last) if open == Some(line.depth) => last.push_str(line.content),
            _ => {
                end_paragraph(paragraphs.last_mut());
                paragraphs.push(format!("{}{}", quote_prefix(line.depth), line.content));
            }
        }
        open = line.soft.then_some(line.depth);
    }
    end_paragraph(paragraphs.last_mut());
    paragraphs.join("\n")
}

/// Ends a paragraph: it keeps no trailing space (a soft line without
/// `DelSp` that ends it would leave one, an empty quoted line its prefix
/// space), except the signature separator.
fn end_paragraph(paragraph: Option<&mut String>) {
    if let Some(p) = paragraph
        && !is_signature_separator(p)
    {
        p.truncate(p.trim_end_matches(' ').len());
    }
}

/// Whether a line (decoded or on the wire) is the signature separator,
/// quoted or not.
pub fn is_signature_separator(line: &str) -> bool {
    let rest = &line[quote_depth(line)..];
    rest == SIGNATURE_SEPARATOR || rest.strip_prefix(' ') == Some(SIGNATURE_SEPARATOR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const NO: DelSp = DelSp(false);
    const YES: DelSp = DelSp(true);

    #[test]
    fn soft_breaks_join_and_fixed_lines_stay() {
        let text =
            "The first paragraph is \r\nlong and \r\nflowed.\r\nA fixed line\r\n\r\nAnother.";
        assert_eq!(
            decode_flowed(text, NO),
            "The first paragraph is long and flowed.\nA fixed line\n\nAnother."
        );
    }

    #[test]
    fn delsp_removes_the_soft_break_space() {
        // DelSp=yes lets a sender break inside a word (CJK text, long URLs).
        // A space that belongs to the text stays: the sender adds another.
        let text = "https://example.org/a/ \nvery/long/path  \nand more";
        assert_eq!(
            decode_flowed(text, YES),
            "https://example.org/a/very/long/path and more"
        );
        assert_eq!(
            decode_flowed(text, NO),
            "https://example.org/a/ very/long/path  and more"
        );
    }

    #[test]
    fn quoted_flowed_lines_join_per_depth() {
        let text = "> Ada wrote a \n> long line\n>> deeper \n>> still\n> back\nOwn text \nhere";
        assert_eq!(
            decode_flowed(text, NO),
            "> Ada wrote a long line\n>> deeper still\n> back\nOwn text here"
        );
        // A soft line before a change of depth ends its paragraph.
        assert_eq!(decode_flowed("> soft \nunquoted", NO), "> soft\nunquoted");
        // Quote marks without the space and empty quoted lines.
        assert_eq!(decode_flowed(">x \n>y\n>\n> z", NO), "> x y\n>\n> z");
    }

    #[test]
    fn stuffing_is_removed() {
        assert_eq!(
            decode_flowed(" From the start\n  indented\n >not a quote", NO),
            "From the start\n indented\n>not a quote"
        );
    }

    #[test]
    fn the_signature_separator_is_fixed() {
        assert_eq!(
            decode_flowed("Thanks \nall\n-- \nAda \nLovelace", NO),
            "Thanks all\n-- \nAda Lovelace"
        );
        assert_eq!(decode_flowed("-- \nAda", YES), "-- \nAda");
    }

    #[test]
    fn fixed_text_is_unchanged() {
        let text = "line one\nline two\n\n> quoted\n>> deeper";
        assert_eq!(decode_flowed(text, NO), text);
        assert_eq!(decode_flowed("", NO), "");
    }

    #[test]
    fn parameters() {
        assert_eq!(flowed_params(Some("Flowed"), None), Some(DelSp(false)));
        assert_eq!(
            flowed_params(Some("flowed"), Some("Yes")),
            Some(DelSp(true))
        );
        assert_eq!(
            flowed_params(Some("flowed"), Some("no")),
            Some(DelSp(false))
        );
        assert_eq!(flowed_params(Some("fixed"), Some("yes")), None);
        assert_eq!(flowed_params(None, None), None);
        assert_eq!(quote_prefix(0), "");
        assert_eq!(quote_prefix(2), ">> ");
        assert_eq!(quote_depth(">> > x"), 2);
        assert!(needs_stuffing("From here") && needs_stuffing(">x") && needs_stuffing(" x"));
        assert!(!needs_stuffing("Fromage"));
    }
}
