#!/bin/sh
# Thin launcher shared by every agent runtime's hooks; the policy lives in
# `aoe-harness agent-hook` (crates/harness/src/agents). The judge is built in the
# pinned tool image from origin/dev, so a branch cannot change the rules that
# judge it. Until origin/dev has this adapter, it is built from this checkout and
# labelled a non-authoritative bootstrap.
#   harness.sh <claude|codex|dsh|pi> <session-start|pre-tool-use|post-tool-use|stop|pre-compact>
#   harness.sh exec duel|ship|ship-status|ship-watch|describe-check|review|review-floor|level-floor|level-stats|review-pr|issue|next|story|roadmap-health|ledger|usage|roadmap|compare|film|dev-server|dev-server-status|dev-server-stop|showcase|showcase-check|showcase-narrate|showcase-session|nightly-triage|dev-ci-status|carry-review|metrics
#   harness.sh build
#   harness.sh program    print what a light gate runs: the judge binary (built if missing) or `cargo run`
set -u
# A Mac runs the launcher, the judge and its containers inside its Linux VM,
# except the ship commands it was asked to run itself (mac-judge.sh).
platform=
if [ "$(uname -s)" = Darwin ]; then
  hooks=$(dirname -- "$0") native=
  [ "${1:-}" != exec ] || native=$("$hooks/mac-judge.sh" goals)
  case " $native " in
    *" ${2:-none} "*) platform=darwin-$(uname -m) ;;
    *) exec "$hooks/colima.sh" "$0" "$@" ;;
  esac
fi
probe=crates/harness/src/agents/runtime.rs
case ${1:-} in
  build) runtime=claude event=build ;;
  program) runtime=claude event=program ;;
  claude|codex|dsh|pi) runtime=$1 event=${2:?usage: harness.sh <runtime> <event>} ;;
  exec)
    # Each command runs dev's judge once dev has it, the bootstrap until then.
    case ${2:-} in
      duel) probe=crates/harness/src/ship/duel/mod.rs ;;
      ship|ship-status|ship-watch|describe-check|level-floor|level-stats) probe=crates/harness/src/ship/mod.rs ;;
      review|review-floor) probe=crates/harness/src/review/mod.rs ;;
      review-pr) probe=crates/harness/src/ship/review_pr.rs ;;
      issue|next) probe=crates/harness/src/ship/issues.rs ;;
      story) probe=crates/harness/src/planning/story.rs ;;
      roadmap-health) probe=crates/harness/src/planning/health.rs ;;
      compare) probe=crates/harness/src/ship/compare/mod.rs ;;
      film) probe=crates/harness/src/ship/film/mod.rs ;;
      dev-server|dev-server-status|dev-server-stop) probe=crates/harness/src/devserver/mod.rs ;;
      showcase) probe=crates/harness/src/ship/showcase/mod.rs ;;
      showcase-check) probe=crates/harness/src/ship/showcase/check.rs ;;
      showcase-narrate) probe=crates/harness/src/ship/showcase/voiceover/mod.rs ;;
      showcase-session) probe=crates/harness/src/ship/showcase/session.rs ;;
      nightly-triage) probe=crates/harness/src/ship/issues/triage.rs ;;
      dev-ci-status) probe=crates/harness/src/ship/issues/dev_ci.rs ;;
      carry-review) probe=crates/harness/src/ship/postpush/carry.rs ;;
      metrics) probe=crates/harness/src/ship/metrics/snapshot.rs ;;
      ledger|usage) probe=crates/harness/src/ledger/mod.rs ;;
      roadmap) probe=crates/harness/src/planning/roadmap.rs ;;
      measure) probe=crates/harness/src/perf_scale/measure/mod.rs ;;
      agent-run) probe=crates/harness/src/agents/run/mod.rs ;;
      *) echo "harness.sh exec: duel, ship, ship-status, ship-watch, describe-check, review, review-floor, level-floor, level-stats, review-pr, issue, next, story, roadmap-health, ledger, usage, roadmap, measure, compare, film, dev-server, dev-server-status, dev-server-stop, showcase, showcase-check, showcase-narrate, showcase-session, nightly-triage, dev-ci-status, carry-review, metrics or agent-run only" >&2; exit 2 ;;
    esac
    runtime=claude event=exec ;;
  *) echo "usage: harness.sh <claude|codex|dsh|pi> <event> | exec ship | build" >&2; exit 2 ;;
esac
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd -P) || exit 2
common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir) || exit 2
judges="$common/aoe-agent-hook"
# What the light gates' rules are made of at one commit. The architecture check
# reads benchmark rows from the checkout, so they count in the binary key alone.
rules() {
  git -C "$root" ls-tree -r "$1" -- crates/harness gates .agents/hooks make Makefile |
    grep -v 'gates/benchmark/rows\.json$' | git -C "$root" hash-object --stdin
}
# The newest judge built from origin/dev that is still kept, or the newest with
# the rules $1. A link is only a borrowed judge (see below).
kept_judge() {
  ls -t "$judges"/*/aoe-harness 2>/dev/null | while IFS= read -r kept; do
    case ${kept#"$judges"/} in bootstrap-*) continue ;; esac
    [ -x "$kept" ] && [ ! -L "$kept" ] || continue
    [ -z "${1:-}" ] || grep -qsx "$1" "${kept%/*}/rules" || continue
    echo "$kept"
    break
  done
}
# No moment to compile: the owner plays (the file AOE_QUIET_FILE names, or else
# ~/.config/aoeworld/quiet, says so), less than 5000 MB are free, a build failed
# in the last half hour, or another call is building, whose judge a ship or a
# review waits for.
busy() {
  grep -qs OWNER-IS-PLAYING "${AOE_QUIET_FILE:-${HOME:-}/.config/aoeworld/quiet}" && return 0
  free=$(awk '/^MemAvailable/ { print int($2 / 1024) }' /proc/meminfo 2>/dev/null)
  [ "${free:-5000}" -lt 5000 ] && return 0
  [ -n "$(find "$judges/build-failed" -mmin -30 2>/dev/null)" ] && return 0
  [ "$event" != exec ] && ! flock -n "$judges/build.lock" true
}
# Light gates can share dev's judge unless their rules diverged; a branch that is
# behind runs a kept judge that was built from the same rules.
if [ "$event" = program ]; then
  own="cargo run --locked -p aoe-harness --"
  base=$(git -C "$root" merge-base HEAD refs/remotes/origin/dev 2>/dev/null) || base=
  if [ -n "${AOE_BRANCH_GATES:-}" ]; then
    echo "$own"; exit 0
  elif [ -z "$base" ] || ! needed=$(rules "$base") || [ "$needed" != "$(rules refs/remotes/origin/dev)" ]; then
    kept=$(kept_judge "${needed:-none}")
    case $kept in ''|*[[:space:]]*) ;; *) echo "$kept"; exit 0 ;; esac
    echo "harness: this checkout is behind origin/dev on the gates and no judge of its rules is kept; running its own build (git rebase origin/dev to use dev's judge)" >&2
    echo "$own"; exit 0
  fi
fi
if resolved=$(git -C "$root" rev-parse refs/remotes/origin/dev "refs/remotes/origin/dev:$probe" 2>/dev/null); then
  revision=${resolved%%[!0-9a-f]*}
  # One judge per set of compiled inputs (crates and the files they embed), not
  # per dev commit: a merge that changes none of them reuses the binary.
  inputs=$(git -C "$root" ls-tree "$revision" -- crates gates fuzz Cargo.toml Cargo.lock rust-toolchain.toml) || exit 2
  [ -n "$inputs" ] || exit 2
  key=$(printf '%s\n' "$inputs" | git -C "$root" hash-object --stdin) || exit 2
  judge="origin/dev $revision"
elif [ -n "$platform" ]; then
  echo "AoeWorld harness: origin/dev has no $probe, and a Mac builds its judge from origin/dev only. Run: git fetch origin dev" >&2
  exit 1
else
  # Bootstrap: the committed HEAD, never uncommitted edits to the judge.
  revision=$(git -C "$root" rev-parse HEAD) || exit 2
  key=bootstrap-$(git -C "$root" rev-parse HEAD:crates/harness) || exit 2
  judge="bootstrap from this checkout's HEAD (non-authoritative)"
fi
binary="$judges/${platform:+$platform/}$key/aoe-harness" kept=
if [ -n "$platform" ]; then
  [ -x "$binary" ] || "$hooks/mac-judge.sh" build "$root" "$revision" "$judges/$platform" "$key" >&2 || exit 1
  # The VM mounts only the home directory, and judges work trees made here.
  case ${TMPDIR:-} in "$HOME"/*) ;; *) TMPDIR=$HOME/.cache/aoe-ship-tmp && export TMPDIR && mkdir -p "$TMPDIR" || exit 1 ;; esac
elif [ ! -x "$binary" ] || [ -L "$binary" ] || [ "$event" = build ]; then
  mkdir -p "$judges" || exit 2
  # Hooks and light gates need a judge with dev's rules, not one of this very
  # commit, unless they run the game code in it (AOE_JUDGE_GAME). While it is no
  # moment to compile, the newest kept judge has to do.
  case $event:$key in
    build:*|*:bootstrap-*) ;;
    *)
      [ "$event" = exec ] || [ -n "${AOE_JUDGE_GAME:-}" ] || kept=$(kept_judge "$(rules "$revision")")
      [ -n "$kept" ] || ! busy || kept=$(kept_judge) ;;
  esac
  if [ -z "$kept" ] && ! flock "$judges/build.lock" sh -c '[ -x "$1" ] && [ ! -L "$1" ] && [ "$2" != build ] || make -C "$3" --no-print-directory agent-hook-build AGENT_HOOK_REVISION="$4" AGENT_HOOK_OUTPUT="$1"' \
    sh "$binary" "$event" "$root" "$revision" >&2; then
    : >"$judges/build-failed"
    case $event:$key in build:*|*:bootstrap-*) ;; *) kept=$(kept_judge) ;; esac
    if [ -z "$kept" ]; then
      echo "AoeWorld harness: the hook judge could not be built. A person must run .agents/hooks/harness.sh build in a terminal (needs Docker)." >&2
      case $event in pre-tool-use) exit 2 ;; *) exit 1 ;; esac
    fi
  fi
  [ ! -x "$binary" ] || [ -L "$binary" ] || rm -f "$judges/build-failed"
  if [ -n "$kept" ]; then
    # The link lets checkouts with an older launcher find the borrowed judge too.
    mkdir -p "${binary%/*}" && flock -n "$judges/build.lock" sh -c '[ -x "$2" ] || ln -sfn "$1" "$2"' sh "$kept" "$binary" 2>/dev/null
    binary=$kept
    judge="$judge, not built yet; a kept judge of origin/dev stands in"
    [ -z "${AOE_JUDGE_GAME:-}" ] || echo "harness: judge $judge, with the game code of its own commit" >&2
  fi
fi
# A judge names its rules, so that a branch that falls behind finds it again.
case ${platform:-${kept:-$key}} in
  darwin-*|bootstrap-*|/*) ;;
  *) [ -s "${binary%/*}/rules" ] || rules "$revision" >"${binary%/*}/rules" ;;
esac
# agent-hook-build installs and cleans output before the build.lock is released.
[ "$event" = build ] && exit 0
if [ "$event" = program ]; then
  case $binary in *[[:space:]]*) echo "$own" ;; *) echo "$binary" ;; esac
  exit 0
fi
if [ "$event" = exec ]; then
  echo "harness: judge $judge${platform:+ ($platform)}" >&2
  # A review reads its policy from the judge's own commit, never a later fetch.
  case $key in
    bootstrap-*) unset AOE_JUDGE_REV ;;
    *) AOE_JUDGE_REV=$revision && export AOE_JUDGE_REV ;;
  esac
  cd "$root" && exec "$binary" "$2"
fi
# A caller that judges another checkout
# names it in AOE_AGENT_HOOK_ROOT; the judge binary still comes from this one.
AOE_AGENT_HOOK_ROOT=${AOE_AGENT_HOOK_ROOT:-$root} AOE_AGENT_HOOK_JUDGE=$judge exec "$binary" agent-hook --runtime "$runtime" "$event"
