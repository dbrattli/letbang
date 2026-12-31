//! Checks the text and position of the errors that the macros report themselves.
//!
//! Errors from the compiler are not covered, since their wording changes between
//! Rust versions. After an intended change, update the expected output with
//! `TRYBUILD=overwrite cargo test --test errors`.

#[test]
fn macro_errors_are_clear() {
    trybuild::TestCases::new().compile_fail("tests/errors/*.rs");
}
