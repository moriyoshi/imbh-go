#!/usr/bin/env bash
# tag-release.sh — create the release tag named by the tree, from an up-to-date `main`.
#
# The tag name is READ FROM `internal/release.Version`; this script deliberately takes no version
# argument. That is the whole point of it. `release.yml` compares the pushed tag against that
# constant and refuses to publish on a mismatch, but it can only do so *after* the push — and a
# pushed tag is permanent, because `proxy.golang.org` caches the tag → commit mapping immutably
# whether or not the release succeeded. `v0.5.0` was lost that way: tagged by hand against a tree
# still declaring `v0.3.0`. A human who cannot type the version cannot mistype it.
#
# The preconditions below are the rest of that guard: the tree must pass `check-version.sh`, be
# clean, be `main`, match `origin/main`, and the tag must exist neither locally nor on the remote.
#
# It stops after creating the *local* tag. Pushing is what publishes, so it stays a separate,
# deliberate command — printed on success.
#
# Usage:
#   bash scripts/tag-release.sh          (or: make tag)
#
# Env:
#   ALLOW_DIRTY   set to 1 to tag a dirty work tree (for a dry run; never for a real release).
#   ALLOW_BRANCH  set to 1 to tag from a branch other than main.
set -euo pipefail
cd "$(dirname "$0")/.."

bash scripts/check-version.sh

version="$(sed -n 's/^const Version = "\(.*\)"/\1/p' internal/release/release.go | head -n1)"
echo

branch="$(git rev-parse --abbrev-ref HEAD)"
if [ "$branch" != "main" ] && [ "${ALLOW_BRANCH:-}" != "1" ]; then
  echo "error: on branch '$branch'; releases are tagged from main (ALLOW_BRANCH=1 to override)" >&2
  exit 1
fi

if [ -n "$(git status --porcelain)" ] && [ "${ALLOW_DIRTY:-}" != "1" ]; then
  echo "error: work tree is dirty; the tag would name a commit that is not what you tested" >&2
  git status --short >&2
  exit 1
fi

# A tag that exists anywhere is a tag that may already be resolvable. Never reuse one — see the
# journal entry on v0.5.0: even a *failed* release burns the version on the module proxy.
if git rev-parse -q --verify "refs/tags/$version" >/dev/null; then
  echo "error: tag $version already exists locally. A published version cannot be moved; bump to the next one instead." >&2
  exit 1
fi
if git remote get-url origin >/dev/null 2>&1; then
  if [ -n "$(git ls-remote --tags origin "refs/tags/$version" 2>/dev/null)" ]; then
    echo "error: tag $version already exists on origin. It is published; bump to the next version instead." >&2
    exit 1
  fi
  # Tagging a commit that is not what main will hold produces a release nobody can reproduce from
  # main. Compare against the remote rather than a possibly-stale local ref.
  remote_main="$(git ls-remote origin refs/heads/main | cut -f1)"
  head="$(git rev-parse HEAD)"
  if [ -n "$remote_main" ] && [ "$remote_main" != "$head" ] && [ "${ALLOW_BRANCH:-}" != "1" ]; then
    echo "error: HEAD ($head) is not origin/main ($remote_main). Merge the release PR and pull first." >&2
    exit 1
  fi
fi

# Annotated and signed, like every tag this repo already carries.
git tag -s "$version" -m "$version"
echo "created signed tag $version at $(git rev-parse --short HEAD)"
echo
echo "Nothing is published yet. To publish:"
echo "  git push origin $version"
echo
echo "That push triggers .github/workflows/release.yml. It cannot be undone: the module proxy caches"
echo "the tag immutably even if the workflow fails, so the version is spent either way."
