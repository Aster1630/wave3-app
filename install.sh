#!/bin/sh
# Installs Wave:3 for the current user only. No root needed.
# Remove it again with: ./install.sh --uninstall
set -eu

bin="${HOME:?}/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
unit="$config/systemd/user/wave3d.service"
autostart="$config/autostart/wave3-tray.desktop"
programs="wave3d wave3ctl wave3-gui wave3-tray"
small_sizes="16x16 22x22 24x24"
icon=org.aetherassembly.Wave3.svg
man="${XDG_DATA_HOME:-$HOME/.local/share}/man/man1/wave3ctl.1"

if [ "${1:-}" = --uninstall ]; then
    systemctl --user disable --now wave3d.service || true
    for p in $programs; do rm -f "${bin:?}/${p:?}"; done
    rm -f "${unit:?}" "${autostart:?}" "${apps:?}/org.aetherassembly.Wave3.desktop" "${man:?}"
    for s in scalable $small_sizes; do rm -f "${icons:?}/${s:?}/apps/${icon:?}"; done
    systemctl --user daemon-reload
    echo "Removed. Still in place, in case you want them:"
    echo "  your remembered settings: ${XDG_STATE_HOME:-$HOME/.local/state}/wave3"
    echo "  your app settings:        $config/wave3"
    echo "  the access rule:          /etc/udev/rules.d/70-wave3.rules (needs sudo to remove)"
    exit 0
fi

cd "$(dirname "$0")"
cargo build --release

for p in $programs; do install -Dm755 "target/release/$p" "$bin/$p"; done
install -Dm644 packaging/wave3d.service "$unit"
install -Dm644 packaging/wave3ctl.1 "$man"
install -Dm644 "packaging/$icon" "$icons/scalable/apps/$icon"
for s in $small_sizes; do
    install -Dm644 packaging/org.aetherassembly.Wave3-small.svg "$icons/$s/apps/$icon"
done
touch "$icons"  # tells desktops their icon cache is out of date
mkdir -p "$apps" "$(dirname "$autostart")"
# Quoted, in case the path has spaces.
exec_path=$(printf %s "$bin" | sed 's/[&|\\]/\\&/g')
sed "s|@BIN@/\(.*\)|\"$exec_path/\1\"|" packaging/org.aetherassembly.Wave3.desktop > "$apps/org.aetherassembly.Wave3.desktop"
sed "s|@BIN@/\(.*\)|\"$exec_path/\1\"|" packaging/wave3-tray.desktop > "$autostart"

systemctl --user daemon-reload
systemctl --user enable wave3d.service
systemctl --user restart wave3d.service

echo
echo "Installed. Open \"Wave:3\" from your app menu."
echo "If it says your mic needs permission, click \"Allow access\" there."
echo "The tray icon appears when you open it, and at every login."
