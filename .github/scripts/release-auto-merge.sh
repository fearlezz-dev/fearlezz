#!/usr/bin/env bash
# Whether the open release pull request merges itself once green, by GitHub's own auto merge.
# `off` holds it while release-please brings it up to date with main. `on` lets one that holds a
# fix merge, so a fix reaches people without anyone remembering it; one with features alone, or
# with a breaking change, waits for a person.
#
# Needs GH_TOKEN of an app: what GitHub's own workflow token merges starts no workflow, so
# nothing would tag the release.
set -euo pipefail

mode=$1
pulls=$(gh pr list --repo "$GITHUB_REPOSITORY" --state open --base main \
  --label "autorelease: pending" --json number,body,autoMergeRequest)
number=$(jq -r '.[0].number // empty' <<< "$pulls")
if [ -z "$number" ]; then
  echo "no release pull request is open"
  exit 0
fi

case "$mode" in
  off)
    if [ "$(jq '.[0].autoMergeRequest != null' <<< "$pulls")" = true ]; then
      gh pr merge "$number" --repo "$GITHUB_REPOSITORY" --disable-auto
    fi
    ;;
  on)
    body=$(jq -r '.[0].body' <<< "$pulls")
    if ! grep -q '^### Bug Fixes' <<< "$body"; then
      echo "#$number holds no fix, so it waits for a person"
    elif grep -qF ' BREAKING CHANGES' <<< "$body"; then
      echo "#$number breaks something, so it waits for a person"
    else
      gh pr merge "$number" --repo "$GITHUB_REPOSITORY" --squash --auto
      echo "#$number holds a fix, so it merges itself once green"
    fi
    ;;
  *)
    echo "the mode is on or off, not '$mode'" >&2
    exit 1
    ;;
esac
