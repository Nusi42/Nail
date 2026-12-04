//! `format=flowed` plain text (RFC 3676) reaches the reader, quoting and the
//! preview as paragraphs; fixed text keeps its lines.

use nail_mime::parse_message;
use pretty_assertions::assert_eq;

fn message(content_type: &str, body: &str) -> Vec<u8> {
    format!(
        "From: Ada <ada@example.org>\r\nTo: Sam <sam@example.net>\r\nSubject: Notes\r\n\
         MIME-Version: 1.0\r\nContent-Type: {content_type}\r\n\r\n{body}"
    )
    .into_bytes()
}

const BODY: &str = "Hello Sam,\r\n\r\nthe meeting notes are \r\nattached, and the \r\nnext date is \
                    Friday.\r\n\r\n> Can we move \r\n> it?\r\n>> First \r\n>> question\r\n\r\n-- \r\nAda";

#[test]
fn flowed_text_reads_as_paragraphs() {
    let parsed = parse_message(&message("text/plain; charset=utf-8; format=flowed", BODY));
    assert_eq!(
        parsed.text,
        "Hello Sam,\n\nthe meeting notes are attached, and the next date is Friday.\n\n\
         > Can we move it?\n>> First question\n\n-- \nAda"
    );
    assert!(
        parsed
            .preview
            .contains("the meeting notes are attached, and the next date is Friday."),
        "{}",
        parsed.preview
    );
}

#[test]
fn delsp_joins_without_the_soft_break_space() {
    let body = "A link: https://example.org/very/ \r\nlong/path and  \r\nmore text.";
    let parsed = parse_message(&message(
        "text/plain; charset=utf-8; format=Flowed; DelSp=Yes",
        body,
    ));
    assert_eq!(
        parsed.text,
        "A link: https://example.org/very/long/path and more text."
    );
}

#[test]
fn fixed_text_keeps_its_lines() {
    for content_type in [
        "text/plain; charset=utf-8",
        "text/plain; charset=utf-8; format=fixed",
    ] {
        let parsed = parse_message(&message(content_type, BODY));
        assert_eq!(
            parsed.text.replace("\r\n", "\n"),
            BODY.replace("\r\n", "\n").trim_end(),
            "{content_type}"
        );
    }
}

#[test]
fn flowed_parts_of_a_multipart_message_are_decoded() {
    let body = "--b\r\nContent-Type: text/plain; format=flowed; delsp=yes\r\n\r\n\
                one  \r\nparagraph\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>one paragraph</p>\r\n--b--\r\n";
    let parsed = parse_message(&message("multipart/alternative; boundary=b", body));
    assert_eq!(parsed.text, "one paragraph");
}
