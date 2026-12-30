#!/usr/bin/env bash
# Full checks are the default, including when the previous revision is unavailable.
set -euo pipefail
if git rev-parse --verify --quiet "$BASE^{commit}" >/dev/null &&
   git diff --quiet "$BASE" HEAD -- . ':(exclude)*.md' &&
   git diff --quiet "$BASE" HEAD -- docs/COMMANDS.md THIRD_PARTY.md; then
  echo "Only handwritten documentation changed"
  echo "build=false" >>"$GITHUB_OUTPUT"
  exit 0
fi

# A normal merge of a tested, up-to-date PR has exactly the same files as its tip.
# Squashes, direct pushes, changed bases and missing CI history get a new build.
if [[ "$GITHUB_EVENT_NAME" == push ]] &&
   tip=$(git rev-parse --verify --quiet 'HEAD^2') &&
   [[ "$(git show -s --format=%P HEAD)" == "$BASE $tip" ]] &&
   git merge-base --is-ancestor "$BASE" "$tip" &&
   git diff --quiet "$tip" HEAD &&
   gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?event=pull_request&status=success&head_sha=$tip" \
      --jq '.workflow_runs[] | select(.head_repository.full_name == .repository.full_name) | .head_sha' |
      grep -Fxq "$tip"; then
  echo "Reusing successful pull request checks for $tip"
  echo "build=false" >>"$GITHUB_OUTPUT"
else
  echo "build=true" >>"$GITHUB_OUTPUT"
fi
