#!/usr/bin/env bash
# Checks that the commits in a range have Conventional Commits subjects.
#
# Usage: scripts/check-commits.sh [range], by default the commits not yet pushed.
set -euo pipefail

range="${1:-origin/main..HEAD}"
# Keep the types in step with .github/workflows/conventional-commits.yml.
types='feat|fix|chore|docs|style|refactor|perf|test|ci|build|revert'
pattern="^($types)(\([^()]+\))?!?: [^ ].*$"

commits="$(git log --no-merges --format='%h %s' "$range")"
failed=0
while read -r hash subject; do
    if [[ -n "$hash" && ! "$subject" =~ $pattern ]]; then
        echo "error: $hash is not a conventional commit: $subject" >&2
        failed=1
    fi
done <<< "$commits"

if (( failed )); then
    echo "expected 'type(scope): description', with a type of: ${types//|/, }" >&2
fi
exit "$failed"
