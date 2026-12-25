//! RFC 3339 times as the contract and the parsed mail carry them.

/// An RFC 3339 time as Unix seconds; `None` when it is not one.
pub(crate) fn unix_of(rfc3339: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(rfc3339)
        .ok()
        .map(|d| d.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_and_other_texts_are_no_times() {
        assert_eq!(unix_of("1970-01-01T01:00:10+01:00"), Some(10));
        assert_eq!(unix_of("1970-01-01T00:00:10Z"), Some(10));
        assert_eq!(unix_of("1970-01-01"), None);
        assert_eq!(unix_of(""), None);
    }
}
