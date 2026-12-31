# Changelog

Changes that matter to users of `letbang`. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). Before 1.0, a new minor version can
contain breaking changes.

## 0.1.0 - Unreleased

The first release.

### Added

- `validation!` and `async_validation!`, which collect the errors of all steps joined
  by `and!`.
- `validate_all`, which checks every item of a list and collects the errors.
- `result!`, `option!`, and `async_result!`, which stop at the first failure.
  `async_result!` runs steps joined by `and!` concurrently.
- `seq!`, which writes a lazy iterator as a block that yields its items.
- `builder!`, with the traits `Builder` and `MergeBuilder`, for other kinds of blocks.
  `ResultBuilder` and `OptionBuilder` are included.
