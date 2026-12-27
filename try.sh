#!/usr/bin/env bash
# Opens the app with a simulated mic. Installs nothing, never changes the real
# mic's settings, and keeps its own in a temporary folder deleted on exit.
set -euo pipefail
cd "$(dirname "$0")"
bin=$PWD/target/release
[ -x "$bin/wave3-gui" ] && [ -x "$bin/wave3d" ] || cargo build --release

tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
mkdir "$tmp/state" "$tmp/config"

# A private message bus, so this can't collide with an installed copy or start
# desktop services.
cat > "$tmp/bus.conf" <<EOF
<busconfig><type>session</type><listen>unix:dir=$tmp</listen>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
EOF

echo "Simulated mic: close the window to finish."
echo "The Mixer page shows your real apps, so volumes and devices changed there really change."
echo "Voice effects and the stream mix only start in the installed app."
XDG_STATE_HOME=$tmp/state XDG_CONFIG_HOME=$tmp/config dbus-run-session --config-file="$tmp/bus.conf" -- bash -c '
  "$1/wave3d" --fake & daemon=$!
  "$1/wave3-gui" || true
  kill "$daemon"; wait "$daemon" 2>/dev/null || true' _ "$bin"
echo "Done. Nothing was installed."
