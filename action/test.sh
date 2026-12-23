#!/usr/bin/env bash
# Checks base.sh against a repository with a pull request, in clones like the
# ones of actions/checkout.
set -euo pipefail

script=$(cd "$(dirname "$0")" && pwd)/base.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com
export GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.com

repo="$work/repo"
git init --quiet --initial-branch=main "$repo"
cd "$repo"
git config uploadpack.allowAnySHA1InWant true
commit() {
  echo "$1" > "$1"
  git add .
  git commit --quiet --message="$1"
  git rev-parse HEAD
}
first=$(commit first)
git switch --quiet --create feature
head=$(commit head)
git switch --quiet main
second=$(commit second)
git switch --quiet --detach
git merge --quiet --no-edit "$head"
merge=$(git rev-parse HEAD)
git switch --quiet main

# expect <expected base> <clone depth> <checked out commit> VARIABLE=value...
expect() {
  local expected=$1 depth=$2 commit=$3 found
  shift 3
  rm -rf "$work/clone"
  git init --quiet "$work/clone"
  cd "$work/clone"
  git remote add origin "file://$repo"
  if [ "$depth" = full ]; then
    git fetch --quiet origin
    git fetch --quiet origin "$commit"
  else
    git fetch --quiet --depth="$depth" origin "$commit"
  fi
  git checkout --quiet --detach "$commit"
  found=$(env DEFAULT_BRANCH=main BASE_SHA= BEFORE_SHA= GITHUB_REF= GITHUB_SHA="$commit" "$@" "$script")
  if [ "$found" != "$expected" ]; then
    echo "expected '$expected', found '$found': $*"
    exit 1
  fi
  if [ -n "$expected" ]; then git cat-file -e "$expected^{tree}"; fi
  if [ "$depth" = full ] && [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    echo "the clone became shallow: $*"
    exit 1
  fi
}

none=0000000000000000000000000000000000000000
for depth in 1 2 full; do
  expect "$second" "$depth" "$merge" EVENT_NAME=pull_request BASE_SHA="$first"
  # The head was checked out instead of the merge.
  expect "$first" "$depth" "$head" EVENT_NAME=pull_request BASE_SHA="$first" GITHUB_SHA="$merge"
  expect "$first" "$depth" "$second" EVENT_NAME=pull_request_target BASE_SHA="$first"
  expect "$second" "$depth" "$merge" EVENT_NAME=merge_group BASE_SHA="$second"
  expect "$first" "$depth" "$second" EVENT_NAME=push BEFORE_SHA="$first" GITHUB_REF=refs/heads/main
  expect "$second" "$depth" "$head" EVENT_NAME=push BEFORE_SHA="$none" GITHUB_REF=refs/heads/feature
  expect "" "$depth" "$second" EVENT_NAME=push BEFORE_SHA="$none" GITHUB_REF=refs/heads/main
  expect "" "$depth" "$second" EVENT_NAME=workflow_dispatch
done
echo "All bases were found"
