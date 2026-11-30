#!/usr/bin/env bash
# **Cut a release: bump, gate, push, tag — and the GitHub Release builds itself.**
#
#   tools/release/release.sh 0.8.8 "the one-line headline" [--notes FILE] [--dry-run]
#
# What it does, in order, and why each step is here rather than left to memory:
#
#   1. Refuses to start unless `main` is clean, current with `origin/main`, and checked out. A release cut from a dirty
#      or stale tree is the failure this script exists to prevent: 0.8.7 shipped a tag whose bump sat on a clone that
#      had not fetched, and the release run then refused the version.
#   2. Bumps `crates/bevy_dark_factory/Cargo.toml` and lets cargo rewrite `Cargo.lock`. Those two files are the whole
#      version bump; `git show a07f300 --name-only` is the proof that a release commit touches nothing else.
#   3. Commits `release: <version>` and pushes through the gate. A release commit is a version bump only, so the gate
#      takes its fast path and writes a `refs/notes/gated` note that inherits the parent's full run.
#   4. Creates the annotated tag `bevy_dark_factory-v<version>` and pushes it.
#
# The tag push is the release: `.github/workflows/release-macos.yml` triggers on it, builds the app with every family
# crate on the mac_air runner, signs it with the Developer ID, notarizes and staples it, and publishes the DMG, the
# update zip and SHA256SUMS as a GitHub Release. **Nothing is built or signed on the machine running this script.**
# That is why this does not run `build_app.sh`: doing so locally produced an unsigned bundle and a signing-identity
# hunt that had nothing to do with the release.
#
# The release workflow refuses a tag whose commit carries no gate note (`tools/loop/require-gate-record.sh`), so step 3
# is not optional; if the gate refuses, this stops before the tag exists.
#
# Exit codes: 0 released (or a dry run that would have), 1 refused or failed, 2 bad usage.
set -euo pipefail

usage() {
  cat >&2 <<'EOF'
usage: release.sh <version> "<headline>" [--notes FILE] [--dry-run]

  <version>    the new crate version, e.g. 0.8.8 (must be greater than the current one)
  "<headline>" one line for the GitHub release body; the detailed body comes from --notes
  --notes FILE markdown body for the release. Default: the commit message of the release commit.
  --dry-run    print every step and stop before the first write

Run from the repository root, on `main`, clean, with `gh` authenticated.
EOF
  exit 2
}

VERSION=""
HEADLINE=""
NOTES_FILE=""
DRY_RUN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --notes) [ $# -ge 2 ] || usage; NOTES_FILE=$2; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage ;;
    -*) echo "release.sh: unknown option $1" >&2; usage ;;
    *) if [ -z "$VERSION" ]; then VERSION=$1; elif [ -z "$HEADLINE" ]; then HEADLINE=$1; else usage; fi; shift ;;
  esac
done
[ -n "$VERSION" ] && [ -n "$HEADLINE" ] || usage
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
  echo "release.sh: '$VERSION' is not a bare x.y.z version" >&2; exit 2
fi
[ -z "$NOTES_FILE" ] || [ -f "$NOTES_FILE" ] || { echo "release.sh: no such notes file: $NOTES_FILE" >&2; exit 2; }

say() { printf 'release.sh: %s\n' "$*"; }
die() { printf 'release.sh: REFUSED: %s\n' "$*" >&2; exit 1; }
run() {
  if [ "$DRY_RUN" = 1 ]; then printf 'release.sh: [dry run] %s\n' "$*"; else "$@"; fi
}

# --- 0. where are we -----------------------------------------------------------------------------------------------
[ -f crates/bevy_dark_factory/Cargo.toml ] || die "run this from the repository root"
command -v cargo >/dev/null || die "cargo is not on PATH"
command -v gh >/dev/null || die "gh is not on PATH (the release workflow publishes the GitHub Release)"
git rev-parse --git-dir >/dev/null 2>&1 || die "this is not a git checkout"

current_branch=$(git rev-parse --abbrev-ref HEAD)
[ "$current_branch" = "main" ] || die "on '$current_branch', not main: a release is cut from main"
[ -z "$(git status --porcelain --untracked-files=no)" ] ||
  die "uncommitted changes: $(git status --porcelain --untracked-files=no | head -3 | tr '\n' ' ')"
say "fetching origin"
git fetch --quiet --tags origin
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] ||
  die "main is not origin/main ($(git rev-parse --short HEAD) vs $(git rev-parse --short origin/main)); pull first"
say "on main at $(git rev-parse --short HEAD), clean"

# --- 1. the version must be new, and the tag must not exist -------------------------------------------------------
current_version=$(cargo metadata --format-version 1 --no-deps 2>/dev/null |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "bevy_dark_factory"))')
say "current version $current_version, releasing $VERSION"
[ "$current_version" != "$VERSION" ] || die "$VERSION is already the version on main"
# **The version is the project's rule, not a sort order.** `tools/loop/version.py` owns it (AGENTS.md, "Versioning: a
# number that is released, never counted"): PATCH stops at 9 and MINOR at 9, so 0.8.7 -> 0.8.8, and asking for 0.8.10 or
# for a version two ahead is refused. `next` is the one legal answer; `check` is the same rule the pre-push gate runs.
legal=$(python3 tools/loop/version.py next 2>/dev/null || true)
if [ -n "$legal" ]; then
  [ "$VERSION" = "$legal" ] ||
    die "$VERSION is not the next version this line releases: version.py next says $legal (PATCH stops at 9)"
fi
python3 tools/loop/version.py check >/dev/null 2>&1 ||
  die "version.py check refuses the current version in the manifest; fix it before releasing"
tag="bevy_dark_factory-v$VERSION"
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
  die "tag $tag already exists (locally or fetched from origin)"
fi
if gh release view "$tag" >/dev/null 2>&1; then
  die "a GitHub Release for $tag already exists"
fi
say "tag $tag is free"

# --- 2. the gate note that the release workflow requires ----------------------------------------------------------
# The workflow refuses a tag whose commit has no refs/notes/gated note. The release commit inherits its parent's record,
# and the pre-push hook writes it, so requiring one on the current HEAD here catches the case where this clone pushes
# past the hook (a missing core.hooksPath) before it becomes a tag that cannot be released.
if [ -n "$(git config --get core.hooksPath || true)" ]; then
  say "core.hooksPath is set: the gate runs on the push below"
else
  say "WARNING: core.hooksPath is unset, so the push below runs no gate and writes no note."
  say "         The release workflow refuses such a tag. Set it with:"
  say "           git config --local core.hooksPath tools/loop/hooks"
  die "refusing to tag a commit that will not carry its gate record"
fi

# --- 3. bump, commit, push ----------------------------------------------------------------------------------------
say "bumping crates/bevy_dark_factory/Cargo.toml to $VERSION"
# **The bump is performed even in a dry run, then undone.** A dry run that skips it cannot check the thing most worth
# checking — that the bump touches the manifest and the lock and nothing else — and would report an empty change set,
# which is exactly the silence that let a release tag get pushed against a stale tree before.
python3 - "$VERSION" <<'PY'
import re, sys
version = sys.argv[1]
path = "crates/bevy_dark_factory/Cargo.toml"
text = open(path).read()
# The package's own `version` line, the first one in the manifest: the `[package]` table is first by convention.
new, n = re.subn(r'(?m)^version = "[^"]+"$', f'version = "{version}"', text, count=1)
if n != 1:
    sys.exit("release.sh: could not find the package version line in " + path)
open(path, "w").write(new)
PY
# **`cargo metadata` does NOT update a workspace member's own version in `Cargo.lock`** — measured 2026-11-30: with the
# manifest at 0.8.8 and the lock at 0.8.7, `--no-deps` left the lock untouched, while `cargo check` rewrote it. A release
# whose lock still named the old version is what the release workflow's version step would then read. `check --lib` is
# the cheapest command that resolves the workspace and is quiet when nothing else changed.
cargo check -q -p bevy_dark_factory --lib >/dev/null ||
  die "cargo check failed while rewriting Cargo.lock; fix the tree before releasing"
changed=$(git status --porcelain --untracked-files=no | awk '{print $2}' | tr '\n' ' ')
case "$changed" in
  "Cargo.lock crates/bevy_dark_factory/Cargo.toml "|"crates/bevy_dark_factory/Cargo.toml Cargo.lock ") ;;
  "") die "the bump changed nothing; is $VERSION already in the manifest?" ;;
  *) die "the bump touched more than the version: $changed (a release commit is the version only)" ;;
esac
say "version bump touches: $changed"
if [ "$DRY_RUN" = 1 ]; then
  git checkout -q -- Cargo.lock crates/bevy_dark_factory/Cargo.toml
  say "[dry run] reverted the bump; the working tree is as it was"
fi

notes_body=""
if [ -n "$NOTES_FILE" ]; then
  notes_body=$(cat "$NOTES_FILE")
else
  notes_body=$(cat <<EOF
# bevy_dark_factory $VERSION

$HEADLINE

Version bump only. The app is built, signed and notarized by the release workflow from this tag.
EOF
)
fi

run git add Cargo.lock crates/bevy_dark_factory/Cargo.toml
run git commit -q -m "release: $VERSION" -m "$HEADLINE

Version bump only."
say "pushing the release commit through the gate (a version bump takes the fast path)"
run git push -q origin HEAD:main
say "pushed $(git rev-parse --short HEAD) to main"

# --- 4. tag -------------------------------------------------------------------------------------------------------
# Annotated, so the tag carries the release body the workflow publishes.
if [ "$DRY_RUN" = 1 ]; then
  printf 'release.sh: [dry run] git tag -a %s\n' "$tag"
  printf 'release.sh: [dry run] git push origin %s\n' "$tag"
  printf 'release.sh: [dry run] would trigger .github/workflows/release-macos.yml and publish "Dark Factory %s"\n' "$VERSION"
  exit 0
fi
git tag -a "$tag" -m "$notes_body"
git push -q origin "$tag"
say "tagged and pushed $tag"

# --- 5. wait for the release the workflow publishes ---------------------------------------------------------------
say "waiting for the release workflow (it builds, signs and notarizes on mac_air; ~20-40 min)"
# GitHub needs a moment to register a tag push, so give the run a few tries to appear.
run_id=""
for _ in 1 2 3 4 5 6; do
  run_id=$(gh run list --workflow release-macos.yml --limit 20 --json databaseId,headBranch,event \
    --jq ".[] | select(.event==\"push\" and .headBranch==\"$tag\") | .databaseId" | head -1)
  [ -n "$run_id" ] && break
  sleep 10
done
if [ -z "$run_id" ]; then
  say "the release run has not appeared yet. The tag is pushed, so it will:"
  say "  gh run list --workflow release-macos.yml"
  say "  https://github.com/dark-incorporated/bevy_dark_factory/releases"
  exit 0
fi
say "release run $run_id; following it (Ctrl-C is safe: the run continues on the runner)"
if gh run watch "$run_id" --exit-status >/dev/null 2>&1; then
  say "release run succeeded"
else
  die "release run $run_id failed: gh run view $run_id --log-failed"
fi

# --- 6. verify the artifact, not the job ------------------------------------------------------------------------
say "verifying the published release"
gh release view "$tag" --json isDraft,assets --jq 'if .isDraft then "draft (not published)" else (.assets|map(.name)|join(", ")) end'
say "done: https://github.com/dark-incorporated/bevy_dark_factory/releases/tag/$tag"
