//! Ids of database rows as clients see them: `<prefix><row>` (`batch-3`,
//! `folder-7`).

/// The row `n` of an id `<prefix><n>`: a positive decimal without sign or
/// spaces; `None` for anything else.
pub fn parse_row_id(id: &str, prefix: &str) -> Option<i64> {
    let n = id.strip_prefix(prefix)?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok().filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_positive_decimal_after_the_prefix() {
        assert_eq!(parse_row_id("batch-3", "batch-"), Some(3));
        for bad in ["batch-", "batch-0", "batch--3", "batch-+3", "batch-3x", "3"] {
            assert_eq!(parse_row_id(bad, "batch-"), None, "{bad}");
        }
    }
}
