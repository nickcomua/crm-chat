#!/usr/bin/env bash
# A Web Push receiver on this computer, for seeing what a network pushes
# without a phone (docs/plans/android.md, "Notifications"). It connects to
# Mozilla's push service as Sunup does, writes its address to
# OUT/address.json and each push, decrypted with the app's own Aesgcm
# (PushKeys.kt), to OUT/push-N.txt. Pushes hold message contents: keep OUT
# private and use test accounts.
#
#   integration/push-probe/run.sh OUT
#
# Then: cargo run -p crm-chat-instagram --example push_check -- register OUT/address.json a
set -euo pipefail
out=${1:?usage: run.sh OUT}
here=$(cd "$(dirname "$0")" && pwd)
keys=$here/../../desktop/gen/android/app/src/main/java/app/crmchat/android/PushKeys.kt
build=$(mktemp -d)
trap 'rm -rf "$build"' EXIT
# The JVM's java.* imports and the Aesgcm object; the rest is Android's.
grep '^import java' "$keys" > "$build/Aesgcm.kt"
sed -n '/^object Aesgcm/,/^}/p' "$keys" >> "$build/Aesgcm.kt"
curl -sfLo "$build/json.jar" https://repo1.maven.org/maven2/org/json/json/20240303/json-20240303.jar
nix shell nixpkgs#kotlin -c kotlinc -nowarn -cp "$build/json.jar" "$build/Aesgcm.kt" "$here/Probe.kt" -include-runtime -d "$build/probe.jar"
mkdir -p "$out"
chmod 700 "$out"
nix shell nixpkgs#jdk -c java -cp "$build/probe.jar:$build/json.jar" ProbeKt "$out"
