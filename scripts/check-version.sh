#!/usr/bin/env bash
# check-version.sh — assert the tree's declared release version is internally consistent and is not
# behind what has already been published.
#
# Why this exists. `.github/workflows/release.yml` compares the pushed tag against
# `internal/release.Version` and refuses to publish when they disagree. That check is correct but it
# can only fire *after* a tag push, which is already the point of no return: `proxy.golang.org`
# caches the tag → commit mapping immutably whether or not the release workflow succeeded, so the
# tag cannot be moved and the version is burned. That is exactly how `v0.5.0` died — tagged against a
# tree still declaring `v0.3.0`, recovered only by giving up the number and shipping `v0.5.1`.
#
# So the disagreement has to become impossible *before* the push, from two directions:
#
#   1. This script, run by CI on every push and pull request. A half-applied bump (the constant moved
#      but the README's `@vX.Y.Z` pins did not, or the reverse) cannot reach `main`, and neither can a
#      version that has gone backwards past an existing tag.
#   2. `scripts/tag-release.sh`, which takes the tag name *from this file* rather than from a human
#      typing it. Combined, the tag literally cannot name a version the tree does not declare.
#
# Usage:
#   bash scripts/check-version.sh
#
# Env:
#   SKIP_TAG_CHECK  set to 1 to skip the "not behind the newest tag" half (e.g. a tagless clone).
set -euo pipefail
cd "$(dirname "$0")/.."

fail=0
err() {
  echo "error: $*" >&2
  fail=1
}

VERSION_RE='^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$'

version="$(sed -n 's/^const Version = "\(.*\)"/\1/p' internal/release/release.go | head -n1)"
if [ -z "$version" ]; then
  echo "error: could not read 'const Version' from internal/release/release.go" >&2
  exit 1
fi
if ! [[ "$version" =~ $VERSION_RE ]]; then
  echo "error: internal/release.Version = '$version' is not vMAJOR.MINOR.PATCH[-prerelease]" >&2
  exit 1
fi
echo "internal/release.Version = $version"

# --- 1. Internal consistency -------------------------------------------------------------------
#
# `scripts/bump-version.sh` rewrites three files with a blanket substitution, so a *correct* bump
# leaves no stale version behind in any of them. The two Go files are checked exhaustively: every
# version-shaped token in them describes this release. The README is checked only on its `@vX.Y.Z`
# module-path pins — the lines a consumer copy-pastes, and therefore the ones whose rot actually
# costs someone something — because its "Cutting a release" section spells `make release
# VERSION=v0.1.2` as a deliberate illustration that must NOT track the current version.
# Comparison is on the `vX.Y.Z` core rather than the whole string, because a version is not the
# rightmost thing on these lines: release.go documents asset names like
# `libimbhgo-v0.7.0-linux-amd64.a.zst`, whose `-linux-amd64` is indistinguishable from a semver
# prerelease suffix to any regex that does not already know the answer. Each file must additionally
# contain the constant verbatim, so a bump that rewrote the cores but dropped the suffix is caught.
# (The residual blind spot — two *different* prereleases of the same core, `v1.0.0-rc1` vs `-rc2`, in
# one file — has never occurred here; no release has ever been a prerelease.)
core="${version%%-*}"

scan() {
  local file="$1" pattern="$2" what="$3" found v
  found="$(grep -oE "$pattern" "$file" | grep -oE 'v[0-9]+\.[0-9]+\.[0-9]+' | sort -u || true)"
  if [ -z "$found" ]; then
    err "$file: no $what found — has the file stopped carrying the version?"
    return
  fi
  while IFS= read -r v; do
    [ "$v" = "$core" ] || err "$file: $what says $v, but internal/release.Version is $version"
  done <<<"$found"
  grep -qF -- "$version" "$file" || err "$file: does not contain the exact version $version"
}

scan internal/release/release.go 'v[0-9]+\.[0-9]+\.[0-9]+' "version reference"
scan cmd/imbhgo-fetch/main.go 'v[0-9]+\.[0-9]+\.[0-9]+' "version reference"
scan README.md '@v[0-9]+\.[0-9]+\.[0-9]+' "module-path pin"

# --- 2. Not behind what is already published ----------------------------------------------------
#
# A tree declaring a version older than an existing tag is the state a release cannot recover from:
# the number it would have to claim is already immutable on the module proxy. Equality is the normal
# steady state (main sits at the last release until the next bump), and greater-than means a release
# is pending, so only strictly-less-than is an error.
if [ "${SKIP_TAG_CHECK:-}" = "1" ]; then
  echo "skipping the published-tag comparison (SKIP_TAG_CHECK=1)"
elif ! git rev-parse --git-dir >/dev/null 2>&1; then
  echo "skipping the published-tag comparison (not a git work tree)"
else
  # Release tags only: a prerelease sorts ahead of its own release under `sort -V`, which would make
  # a v0.7.0-rc1 tag look newer than v0.7.0.
  newest="$(git tag --list 'v[0-9]*.[0-9]*.[0-9]*' | grep -E "$VERSION_RE" | grep -v -- '-' | sort -V | tail -n1)"
  if [ -z "$newest" ]; then
    echo "no release tags found; skipping the published-tag comparison"
  else
    echo "newest published tag  = $newest"
    # `sort -V | head -1` names the smaller of the two; the version is behind only if it is that one
    # and the two are not equal.
    if [ "$version" != "$newest" ] &&
      [ "$(printf '%s\n%s\n' "$version" "$newest" | sort -V | head -n1)" = "$version" ]; then
      err "internal/release.Version ($version) is BEHIND the published tag $newest. Tagging from this tree would either reuse a burned version or fail release.yml's version gate; bump past $newest instead."
    fi
  fi
fi

if [ "$fail" -ne 0 ]; then
  echo "version check FAILED" >&2
  exit 1
fi
echo "version check passed"
