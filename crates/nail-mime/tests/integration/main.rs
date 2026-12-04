//! Integration tests of `nail-mime`, built as one test binary so the crate and
//! its dependencies are linked once.
#![cfg(test)]

mod corpus;
mod flowed;
mod markdown;
mod shown_in_body;
