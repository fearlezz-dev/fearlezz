#!/usr/bin/env bash
# Starts the failed jobs of an ended run again when the only thing wrong is that GitHub never gave
# its macOS job a machine. Anything else, and anything it cannot tell, leaves the run as it is:
# a check that ran and failed, a cancelled run, and a run that had its three attempts.
#
# RUN_ID and ATTEMPT name the run that ended. Needs GH_TOKEN with actions: write, and read access to
# checks, contents and pull requests.
set -euo pipefail

most=3
repo=repos/$GITHUB_REPOSITORY

leave() {
  echo "run $RUN_ID stays as it is: $1"
  exit 0
}

run=$(gh api "$repo/actions/runs/$RUN_ID")
of_run() { jq -r "$1" <<< "$run"; }

if [ "$(of_run .status)" != completed ] || [ "$(of_run .run_attempt)" != "$ATTEMPT" ]; then
  leave "it was started again already"
fi
# A run someone cancelled late can have a missing Mac as its only job that did not pass.
[ "$(of_run .conclusion)" = failure ] || leave "it did not fail"
[ "$ATTEMPT" -lt "$most" ] || leave "it had $ATTEMPT attempts, and $most is the most"
[ "$(of_run .head_repository.full_name)" = "$GITHUB_REPOSITORY" ] || leave "it is from a fork"
workflow=$(basename "$(of_run .path)")

# Every job that did not pass. The proof's gate always fails when a leg is missing, so its failure
# says nothing of its own: it judges again once the Mac is there. A cancelled gate is counted.
wrong=$(gh api --paginate "$repo/actions/runs/$RUN_ID/attempts/$ATTEMPT/jobs?per_page=100" --jq '.jobs[] | tojson' |
  jq -sc --arg workflow "$workflow" 'map(
    select(.conclusion | IN("success", "skipped", "neutral") | not)
    | select(($workflow == "proof.yml" and .name == "proof" and .conclusion == "failure") | not))')
[ "$wrong" != "[]" ] || leave "no job waited for a machine"
other=$(jq -r 'map(select((
    .conclusion == "cancelled" and .runner_id == 0 and .steps == []
    and any(.labels[]; startswith("macos"))
  ) | not) | .name) | join(", ")' <<< "$wrong")
[ -z "$other" ] || leave "$other did not pass for another reason"

# A job cancelled while it still waited looks the same, so GitHub's own words decide.
for job in $(jq -r '.[].id' <<< "$wrong"); do
  notes=$(gh api "$repo/check-runs/$job/annotations?per_page=100" --jq '.[].message')
  if ! grep -qF 'The job was not acquired by Runner of type hosted' <<< "$notes" || grep -qi 'cancel' <<< "$notes"; then
    leave "GitHub does not say that job $job never got a machine"
  fi
done

# A newer proof shares the older one's concurrency group, so starting the older one would cancel
# it. A push that lands between this look and the start can still lose its proof that way. Runs of
# a fork, and of a pull request beside a push of the same branch, are in another group. Releases have no such group, and a push after a release starts a run that releases nothing.
if [ "$workflow" = proof.yml ]; then
  branch=$(of_run '.head_branch | @uri')
  sha=$(of_run .head_sha)
  newest=$(gh api "$repo/actions/workflows/proof.yml/runs?branch=$branch&per_page=50" |
    jq --arg repository "$GITHUB_REPOSITORY" --arg event "$(of_run .event)" '[.workflow_runs[]
      | select(.head_repository.full_name == $repository)
      | select((.event == "pull_request") == ($event == "pull_request")) | .id] | max')
  [ "$newest" = "$RUN_ID" ] || leave "a newer run proves its branch"
  tip=$(gh api "$repo/branches/$branch" --jq .commit.sha)
  [ "$tip" = "$sha" ] || leave "its branch has moved on"
  if [ "$(of_run .event)" = pull_request ]; then
    open=$(gh api "$repo/pulls?state=open&head=${GITHUB_REPOSITORY%%/*}:$branch" --jq length)
    [ "$open" != 0 ] || leave "its pull request is closed"
  fi
fi

gh api --method POST "$repo/actions/runs/$RUN_ID/rerun-failed-jobs"
echo "run $RUN_ID starts again, attempt $((ATTEMPT + 1)) of $most: GitHub had no machine for $(jq -r 'map(.name) | join(", ")' <<< "$wrong")"
