#!/usr/bin/env bash
# Pushes every store path this CI job added to the Attic cache on alta
# (nickcomua/nixos, flake-parts/hosts/alta/attic.nix). Attic skips paths that
# cache.nixos.org already has. Usage: attic-push.sh <file listing the store
# before the build>
set -euo pipefail

before=$1
if [ -z "${ATTIC_TOKEN:-}" ]; then
  echo "ATTIC_TOKEN is not set (e.g. a pull request from a fork); not pushing."
  exit 0
fi

attic=$(nix build --no-link --print-out-paths --inputs-from . nixpkgs#attic-client)/bin/attic
"$attic" login alta https://cache.kaminazuma.com "$ATTIC_TOKEN"

new=$RUNNER_TEMP/new-store-paths
# The cache is public, and Google's Android SDK licence does not allow
# redistributing the SDK: its components and the archives fetched from Google
# (nix/android-sdk.nix) stay out, and Nix fetches them from Google instead.
# Paths go up on their own, not with their closures, so a path that refers
# to the SDK does not bring it along. Every other new path is in the list,
# and the rest of a closure was already in a cache before the job.
google='^/nix/store/[a-z0-9]{32}-(androidsdk|android-sdk-|androidenv-|android-ndk-|build-tools_|platform-[0-9.]+_|platform-tools_|commandlinetools-|sdk-tools-linux-|cmake-[0-9.]+-linux\.zip)'
# Personal builds (flake.nix, `desktop-personal` and `android.personal`) hold
# AGPL-3.0 code and are given to nobody. CI builds none; should one be here,
# it stays here.
personal='^/nix/store/[a-z0-9]{32}-crm-chat-.*personal'
nix path-info --all | sort | comm -13 <(sort "$before") - | grep -v '\.drv$' |
  grep -vE "$google" | grep -vE "$personal" > "$new" || true
echo "$(wc -l < "$new" | tr -d ' ') new store paths"
"$attic" push alta:nickcomua --no-closure --stdin < "$new"
