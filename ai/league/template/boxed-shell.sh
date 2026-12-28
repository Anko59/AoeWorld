#!/bin/bash
# Claude supplies one shell command. Only the job persists writes.
set -eu
job=${LEAGUE_JOB:?}
hide=()
for d in "$HOME/.ssh" "$HOME/.gnupg" "$HOME/.config" "$HOME/.claude" "$HOME/.codex" "$HOME/.pi" "$HOME/.local/share/keyrings" "$HOME/.aws" "$HOME/.docker" /run /var/tmp; do
    if [ -d "$d" ]; then hide+=(--tmpfs "$d"); fi
done
for f in "$HOME/.claude.json" "$HOME/.netrc" "$HOME/.git-credentials" "$HOME/.npmrc"; do
    if [ -f "$f" ]; then hide+=(--ro-bind /dev/null "$f"); fi
done
exec /usr/bin/bwrap --unshare-all --die-with-parent --cap-drop ALL --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp \
    "${hide[@]}" --bind "$job" "$job" --chdir "$PWD" --clearenv --setenv PATH /usr/bin:/bin \
    --setenv HOME "$HOME" --setenv LEAGUE_JOB "$job" --setenv TMPDIR "$job/tmp" --setenv TMPPREFIX "$job/tmp/zsh" \
    --setenv LANG C.UTF-8 /bin/bash -c "$*"
