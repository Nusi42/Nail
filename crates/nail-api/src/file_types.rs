//! File types by file-name extension: the one table the core reads both
//! ways (an attachment's type from its name, a name's extension from a
//! type).

/// `(extension, media type)` of the common file types; the first
/// extension of a type is the one names get.
const FILE_TYPES: &[(&str, &str)] = &[
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    ("md", "text/markdown"),
    ("html", "text/html"),
    ("htm", "text/html"),
    ("pdf", "application/pdf"),
    ("json", "application/json"),
    ("ics", "text/calendar"),
    ("vcf", "text/vcard"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
    ("zip", "application/zip"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
];

/// The media type of a file name's extension, when it is a common one.
#[must_use]
pub fn type_of_name(filename: &str) -> Option<&'static str> {
    let (_, ext) = filename.rsplit_once('.')?;
    FILE_TYPES
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map(|(_, t)| *t)
}

/// The extension names of a media type get (without the dot), when it is
/// a common one. Parameters (`; charset=…`) and case are ignored.
#[must_use]
pub fn extension_of_type(media_type: &str) -> Option<&'static str> {
    let essence = media_type.split(';').next().unwrap_or_default().trim();
    FILE_TYPES
        .iter()
        .find(|(_, t)| t.eq_ignore_ascii_case(essence))
        .map(|(e, _)| *e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_extensions_read_both_ways() {
        assert_eq!(type_of_name("Report.PDF"), Some("application/pdf"));
        assert_eq!(type_of_name("photo.jpeg"), Some("image/jpeg"));
        assert_eq!(type_of_name("no-extension"), None);
        assert_eq!(type_of_name("x.unknown"), None);
        assert_eq!(extension_of_type("image/jpeg"), Some("jpg"));
        assert_eq!(extension_of_type("Image/GIF"), Some("gif"));
        assert_eq!(extension_of_type("text/plain; charset=utf-8"), Some("txt"));
        assert_eq!(extension_of_type("application/x-unknown"), None);
        // Every type's first extension maps back to it.
        for (_, media_type) in FILE_TYPES {
            let ext = extension_of_type(media_type).unwrap();
            assert_eq!(type_of_name(&format!("a.{ext}")), Some(*media_type));
        }
    }
}
