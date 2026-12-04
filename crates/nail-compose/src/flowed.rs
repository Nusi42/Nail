//! `text/plain; format=flowed` (RFC 3676) encoding.
//!
//! Long paragraphs are wrapped at 72 characters with soft line breaks (a
//! trailing space), so receiving clients can reflow them; quoted lines keep
//! their `>` depth on every wrapped line; lines that start with a space,
//! `>` (outside a quote) or `From ` are space-stuffed. The signature
//! separator `-- ` stays as it is. The RFC 3676 facts (separator, quote
//! depth and prefix, stuffing) are shared with the decoder in
//! [`nail_mime::flowed`].

use nail_mime::flowed::{SIGNATURE_SEPARATOR, needs_stuffing, quote_depth, quote_prefix};

const WIDTH: usize = 72;

/// Encodes text (LF or CRLF line ends) as format=flowed with LF line ends.
pub fn encode_flowed(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if line == SIGNATURE_SEPARATOR {
            out.push_str(line);
            continue;
        }
        let depth = quote_depth(line);
        let rest = &line[depth..];
        let content = if depth > 0 {
            rest.strip_prefix(' ').unwrap_or(rest)
        } else {
            rest
        };
        // Trailing spaces would mark a soft break: a hard line has none.
        let content = content.trim_end_matches(' ');
        let prefix = if depth > 0 {
            quote_prefix(depth)
        } else if needs_stuffing(content) {
            " ".to_owned()
        } else {
            String::new()
        };
        let wrapped = wrap(
            content,
            WIDTH.saturating_sub(prefix.chars().count()).max(20),
        );
        let last = wrapped.len() - 1;
        for (i, piece) in wrapped.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            // Continuation lines of an unquoted paragraph need stuffing too.
            let stuff = i > 0 && depth == 0 && needs_stuffing(piece);
            if i > 0 && stuff && prefix.is_empty() {
                out.push(' ');
            }
            out.push_str(&prefix);
            out.push_str(piece);
            if i < last {
                out.push(' ');
            }
        }
    }
    out
}

/// Splits `line` into pieces of at most `width` characters at spaces (the
/// space that ends a piece is dropped; the caller adds it back as the soft
/// break). Words longer than `width` stay whole, and a lone `--` keeps the
/// next word; leading and repeated spaces are kept.
fn wrap(line: &str, width: usize) -> Vec<String> {
    if line.chars().count() <= width {
        return vec![line.to_owned()];
    }
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;
    // No word in `current` yet (an empty word, from a leading or repeated
    // space, counts as one).
    let mut fresh = true;
    for word in line.split(' ') {
        let len = word.chars().count();
        // A piece that is only `--` would go out as `-- ` with its soft
        // break: the signature separator, which RFC 3676 forbids as a
        // flowed line. So the dashes keep the next word.
        let lone_dashes = SIGNATURE_SEPARATOR.strip_suffix(' ') == Some(current.as_str());
        if !fresh && !lone_dashes && current_len > 0 && current_len + 1 + len > width {
            pieces.push(std::mem::take(&mut current));
            current_len = 0;
            fresh = true;
        }
        if !fresh {
            current.push(' ');
            current_len += 1;
        }
        current.push_str(word);
        current_len += len;
        fresh = false;
    }
    pieces.push(current);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_mime::flowed::{DelSp, decode_flowed, is_signature_separator};
    use pretty_assertions::assert_eq;

    /// The reader's decoder: every encoding must read back as written.
    fn decode(text: &str) -> String {
        decode_flowed(text, DelSp(false))
    }

    #[test]
    fn wraps_long_paragraphs_with_soft_breaks() {
        let long = "word ".repeat(40).trim_end().to_owned();
        let encoded = encode_flowed(&format!("{long}\nshort"));
        for line in encoded.lines() {
            assert!(line.chars().count() <= 73, "{line:?}");
        }
        let lines: Vec<&str> = encoded.lines().collect();
        assert!(lines[0].ends_with(' '), "soft break: {:?}", lines[0]);
        assert_eq!(*lines.last().unwrap(), "short");
        assert_eq!(decode(&encoded), format!("{long}\nshort"));
    }

    #[test]
    fn quotes_keep_their_depth_and_stuffing_is_applied() {
        let long_quote = format!(">> {}", "quoted ".repeat(20).trim_end());
        let text = format!("From the start\n >indented\n{long_quote}\n-- \nAda  ");
        let encoded = encode_flowed(&text);
        let lines: Vec<&str> = encoded.lines().collect();
        assert_eq!(lines[0], " From the start");
        assert_eq!(lines[1], "  >indented");
        assert!(lines[2].starts_with(">> quoted") && lines[2].ends_with(' '));
        assert!(lines[3].starts_with(">> quoted"));
        assert!(encoded.contains("\n-- \nAda"), "{encoded:?}");
        assert!(encoded.ends_with("Ada"), "hard line has no trailing space");
        assert_eq!(
            decode(&encoded),
            format!("From the start\n >indented\n{long_quote}\n-- \nAda")
        );
    }

    /// Encoding then decoding gives the text back (in the form the decoder
    /// writes: quote marks then one space, no trailing spaces).
    #[test]
    fn encode_then_decode_round_trips() {
        let long = "lorem ipsum dolor ".repeat(12).trim_end().to_owned();
        let texts = [
            String::new(),
            "short".to_owned(),
            long.clone(),
            format!("{long}\n\n{long}\nfixed line\nanother"),
            format!("> {long}\n>> {long}\n>\n> end"),
            format!("From here\n >space first\n{long} From the end"),
            format!(" {long}"),
            format!("Thanks\n-- \nAda\n{long}"),
            format!("> {long}\n{long}"),
        ];
        for text in texts {
            let encoded = encode_flowed(&text);
            for line in encoded.lines() {
                assert!(line.chars().count() <= WIDTH + 1, "{line:?}");
            }
            assert_round_trip(&text);
        }
    }

    /// Encodes `text`, checks that wrapping made no signature separator
    /// line and that it reads back as written (LF and CRLF on the wire).
    fn assert_round_trip(text: &str) {
        let encoded = encode_flowed(text);
        let separators = |t: &str| t.lines().filter(|l| is_signature_separator(l)).count();
        assert_eq!(separators(&encoded), separators(text), "{encoded:?}");
        assert_eq!(decode(&encoded), text, "{encoded:?}");
        assert_eq!(decode(&encoded.replace('\n', "\r\n")), text);
    }

    /// A lone `--` at a wrap point never becomes a `-- ` line, quoted or not.
    #[test]
    fn a_lone_double_dash_never_becomes_a_signature_separator() {
        let text = format!("{} -- {}", "a".repeat(70), "b".repeat(70));
        for text in [
            text.clone(),
            format!("> {text}"),
            format!(">> {text}"),
            format!("-- {}", "b".repeat(80)),
            format!("{} --", "a".repeat(80)),
            format!("{} --  {}", "a".repeat(70), "b".repeat(70)),
        ] {
            assert_round_trip(&text);
        }
        // The dashes keep the next word.
        assert_eq!(
            encode_flowed(&text),
            format!("{} \n-- {}", "a".repeat(70), "b".repeat(70))
        );
    }

    #[test]
    fn long_words_stay_whole() {
        let url = format!("https://example.org/{}", "x".repeat(100));
        assert_eq!(encode_flowed(&url), url);
    }
}
