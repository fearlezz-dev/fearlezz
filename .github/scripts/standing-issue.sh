#!/usr/bin/env bash
# Keeps one open issue while something that runs by itself is broken: the first failure opens
# it, a later one comments on it, and it closes when the thing works again.
#
# TITLE names the issue, OUTCOME is `failed` or `works`, SAYS is what to tell (with a link to the
# run). ASSIGNEE is who to tell of a run a bot started. Needs GH_TOKEN with issues: write.
set -euo pipefail

# Listed, not searched: the search index lags, which could open a second issue.
export TITLE
# shellcheck disable=SC2016 # jq reads $ENV, not the shell.
number=$(gh issue list --repo "$GITHUB_REPOSITORY" --state open --limit 500 \
  --json number,title --jq 'map(select(.title == $ENV.TITLE))[0].number // empty')

case "$OUTCOME" in
  failed)
    if [ -n "$number" ]; then
      gh issue comment "$number" --repo "$GITHUB_REPOSITORY" --body "$SAYS"
    else
      # GitHub tells an assignee, also one who does not watch the repository; a bot cannot be one.
      who=$GITHUB_ACTOR
      [[ $who != *"[bot]" ]] || who=${ASSIGNEE:-}
      new=(gh issue create --repo "$GITHUB_REPOSITORY" --title "$TITLE" --body "$SAYS")
      # An issue without an assignee says more than none, when GitHub refuses the name.
      if [ -z "$who" ] || ! "${new[@]}" --assignee "$who"; then
        "${new[@]}"
      fi
    fi
    ;;
  works)
    if [ -n "$number" ]; then
      gh issue close "$number" --repo "$GITHUB_REPOSITORY" --comment "It works again. $SAYS"
    fi
    ;;
  *)
    echo "OUTCOME is failed or works, not '$OUTCOME'" >&2
    exit 1
    ;;
esac
