#!/usr/bin/env bash
# Prints the commit that the checked out code is compared with to find new
# migrations. Prints nothing if every migration has to be checked.
#
# The checkout is usually shallow, so commits that are missing are fetched. A
# full clone is left as it is.
set -euo pipefail

depth=
if [ "$(git rev-parse --is-shallow-repository)" = true ]; then depth=1; fi

have() {
  git cat-file -e "$1^{commit}" 2>/dev/null
}

fetch() {
  have "$1" || git fetch --quiet --no-tags ${depth:+"--depth=$depth"} origin "$1" >&2
}

is_commit() {
  [[ "$1" =~ ^[0-9a-f]{40,64}$ && ! "$1" =~ ^0+$ ]]
}

case "$EVENT_NAME" in
  pull_request)
    # What was checked out is a merge of the pull request into its base.
    if [ "$(git rev-parse HEAD)" = "$GITHUB_SHA" ]; then
      if ! have 'HEAD^1'; then
        git fetch --quiet --no-tags --depth=2 origin "$GITHUB_SHA" >&2
      fi
      if have 'HEAD^2'; then
        git rev-parse 'HEAD^1'
        exit
      fi
    fi
    fetch "$BASE_SHA"
    echo "$BASE_SHA"
    ;;
  pull_request_target | merge_group)
    fetch "$BASE_SHA"
    echo "$BASE_SHA"
    ;;
  push)
    if is_commit "$BEFORE_SHA" && fetch "$BEFORE_SHA"; then
      echo "$BEFORE_SHA"
    elif [ "$GITHUB_REF" != "refs/heads/$DEFAULT_BRANCH" ]; then
      # A new branch or tag, or one whose history was replaced.
      git fetch --quiet --no-tags ${depth:+"--depth=$depth"} origin "refs/heads/$DEFAULT_BRANCH" >&2
      git rev-parse FETCH_HEAD
    fi
    ;;
esac
