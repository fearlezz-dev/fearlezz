#!/usr/bin/env bash
# Puts the files given on the hidden release (a draft) of $TAG, then makes it public. Until then
# nobody is offered it, so a build that fails leaves people on the last good release.
#
# Tells the steps after it whether this is the newest release. An older one, finished late or
# built again, never becomes the one people install, and what follows the newest release (the
# major version tag and the tap) stays as it is.
set -euo pipefail

latest=$(gh release view --repo "$GITHUB_REPOSITORY" --json tagName --jq .tagName)
newest=false
if [ "$(printf '%s\n' "$latest" "$TAG" | sort -V | tail -n 1)" = "$TAG" ]; then
  newest=true
else
  echo "$TAG is older than $latest; the major version tag and the tap stay as they are"
fi

gh release upload "$TAG" "$@" --clobber --repo "$GITHUB_REPOSITORY"
gh release edit "$TAG" --draft=false --latest="$newest" --repo "$GITHUB_REPOSITORY"
echo "newest=$newest" >> "$GITHUB_OUTPUT"
