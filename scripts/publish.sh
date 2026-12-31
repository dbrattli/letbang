#!/usr/bin/env bash
# Publishes both crates to crates.io, skipping a version that is already there, so that
# it can run again after a failure.
#
# Usage: CARGO_REGISTRY_TOKEN=... scripts/publish.sh
set -euo pipefail

is_published() {
    local crate="$1" version="$2" releases
    # The registry's index keeps a crate under the first letters of its name. It has no
    # entry before the first release.
    releases="$(curl --silent --fail "https://index.crates.io/${crate:0:2}/${crate:2:2}/$crate")" ||
        return 1
    [[ "$releases" == *"\"vers\":\"$version\""* ]]
}

# In this order, because `letbang` needs the same version of `letbang-macros`.
for crate in letbang-macros letbang; do
    version="$(cargo pkgid --package "$crate" | sed 's/.*[#@]//')"
    if is_published "$crate" "$version"; then
        echo "$crate $version is already published."
    else
        # Waits until the version is available. Compiles nothing, since dependencies could
        # then read the token. Run `cargo package --workspace` first to check the crates.
        cargo publish --locked --no-verify --package "$crate"
    fi
done
