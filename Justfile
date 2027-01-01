# List available tasks
default:
    just --list

# Format Rust sources
fmt:
    cargo fmt --all

# Check formatting without modifying files
fmt-check:
    cargo fmt --all -- --check

# Check all Cargo targets
check:
    cargo check --workspace --all-targets

# Run tests
test:
    cargo test --workspace

# Run Clippy with warnings denied
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Run Clippy on the library without the macros
clippy-no-macros:
    cargo clippy -p letbang --lib --no-default-features -- -D warnings

# Build API documentation
doc:
    cargo doc --workspace --no-deps

# Run the full local check suite
ci: fmt-check check test clippy clippy-no-macros doc

# Check that commits have Conventional Commits subjects
check-commits range="origin/main..HEAD":
    scripts/check-commits.sh {{range}}

# Preview the next release, without changing anything
shipit *args:
    dotnet tool restore
    dotnet shipit --dry-run --skip-invalid-commit --skip-merge-commit {{args}}

# Remove build artifacts
clean:
    cargo clean
