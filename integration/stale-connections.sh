#!/bin/sh
# Times a voice message sent over connections that died without a word, as
# a phone's do when its network changes, a carrier drops them while idle or
# Android freezes the app in the background (docs/plans/messaging-features.md,
# "Dead connections").
#
# Runs the helper in its own network namespace (pasta, from passt), where
# nft needs no root: once B's first voice message is sent, every TCP
# connection open by then is silently dropped, and B sends a second one.
#
#   nix shell nixpkgs#passt nixpkgs#nftables nixpkgs#iproute2 -c \
#     secretspec run -f secretspec.toml --provider bws --scope integration -- \
#     pasta --config-net -- integration/stale-connections.sh \
#     <crm-chat-integration-desktop> <voice.ogg> offline|online|network
#
# (The helper needs TDLib on LD_LIBRARY_PATH, and SECRETSPEC_REASON set.)
set -eu
helper=$1
file=$2
mode=$3
signals=$(mktemp -d)
nft add table inet stale
nft add chain inet stale out '{ type filter hook output priority 0 ; }'
nft add chain inet stale in '{ type filter hook input priority 0 ; }'
"$helper" peer-send-stale "$file" "$signals" "$mode" &
pid=$!
until [ -f "$signals/ready" ] || ! kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
ports=$(ss -Htn state established | awk '{print $3}' | sed 's/.*://' | sort -u)
for port in $ports; do
  nft add rule inet stale out tcp sport "$port" drop
  nft add rule inet stale in tcp dport "$port" drop
done
echo "stale-connections: dropped $(echo "$ports" | wc -w) connections"
touch "$signals/dropped"
status=0
wait "$pid" || status=$?
rm -rf "$signals"
exit "$status"
