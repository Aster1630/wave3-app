#!/usr/bin/env bash
# Builds packages into target/packages. Usage: packaging/build.sh [deb] [rpm] [arch]
# With no arguments, builds every kind this computer has the tools for.
#
# A package only runs on systems at least as new as the one that built it, so
# build the ones for other people on an old release, such as Debian stable.
set -euo pipefail
cd "$(dirname "$0")/.."

name=wave3-app
maintainer="Aster (AetherAssembly) <support@aetherassembly.org>"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
# "~" sorts a beta before its release. Arch has no "~" and doesn't need one.
tilde=${version/-/\~}
out=$PWD/target/packages
root=$out/root
machine=$(uname -m)

kinds=("$@")
if [ $# = 0 ]; then
    if command -v dpkg-deb >/dev/null; then kinds+=(deb); fi
    if command -v rpmbuild >/dev/null; then kinds+=(rpm); fi
    if command -v makepkg >/dev/null; then kinds+=(arch); fi
fi

cargo build --release

# The files every package installs.
rm -rf "${out:?}"
for p in wave3d wave3ctl wave3-gui wave3-tray; do
    install -Dm755 "target/release/$p" "$root/usr/bin/$p"
done
put() { install -Dm644 "$1" "$root/$2"; }
# Only this program may touch the mic over USB, so packages need no udev rule.
install -Dm755 target/release/wave3-usbd "$root/usr/lib/wave3-app/wave3-usbd"
system=packaging/system
put $system/wave3-usbd.service usr/lib/systemd/system/wave3-usbd.service
put $system/org.aetherassembly.Wave3.Usb.service usr/share/dbus-1/system-services/org.aetherassembly.Wave3.Usb.service
put $system/org.aetherassembly.Wave3.Usb.conf usr/share/dbus-1/system.d/org.aetherassembly.Wave3.Usb.conf
put $system/org.aetherassembly.wave3.policy usr/share/polkit-1/actions/org.aetherassembly.wave3.policy
put packaging/wave3ctl.1 usr/share/man/man1/wave3ctl.1
put packaging/wave3d.service usr/lib/systemd/user/wave3d.service
put packaging/org.aetherassembly.Wave3.service usr/share/dbus-1/services/org.aetherassembly.Wave3.service
put packaging/org.aetherassembly.Wave3.desktop usr/share/applications/org.aetherassembly.Wave3.desktop
put packaging/wave3-tray.desktop etc/xdg/autostart/wave3-tray.desktop
icons=usr/share/icons/hicolor
put packaging/org.aetherassembly.Wave3.svg $icons/scalable/apps/org.aetherassembly.Wave3.svg
for s in 16x16 22x22 24x24; do
    put packaging/org.aetherassembly.Wave3-small.svg $icons/$s/apps/org.aetherassembly.Wave3.svg
done
sed -i 's|%h/.local/bin|/usr/bin|' "$root/usr/lib/systemd/user/wave3d.service"
sed -i 's|@BIN@|/usr/bin|' "$root"/usr/share/applications/*.desktop "$root"/etc/xdg/autostart/*.desktop

build_deb() {
    local tree=$out/deb arch glibc
    case $machine in x86_64) arch=amd64 ;; aarch64) arch=arm64 ;; *) arch=$machine ;; esac
    cp -a "$root" "$tree"
    install -Dm644 LICENSE "$tree/usr/share/doc/$name/copyright"
    gzip -9n "$tree/usr/share/man/man1/wave3ctl.1"
    # The newest glibc any of the programs asks for.
    glibc=$(objdump -T "$tree"/usr/bin/* "$tree"/usr/lib/wave3-app/* | grep -oP 'GLIBC_\K[0-9.]+' | sort -Vu | tail -1)
    mkdir "$tree/DEBIAN"
    sed -e "s|@VERSION@|$tilde|" -e "s|@ARCH@|$arch|" -e "s|@GLIBC@|$glibc|" \
        -e "s|@MAINTAINER@|$maintainer|" -e "s|@SIZE@|$(du -sk "$root" | cut -f1)|" \
        packaging/deb/control > "$tree/DEBIAN/control"
    echo /etc/xdg/autostart/wave3-tray.desktop > "$tree/DEBIAN/conffiles"
    install -m755 packaging/deb/postinst packaging/deb/prerm packaging/deb/postrm "$tree/DEBIAN/"
    (cd "$tree" && find usr etc -type f -exec md5sum {} + > DEBIAN/md5sums)
    dpkg-deb --root-owner-group -Zxz --build "$tree" "$out/${name}_${version}_$arch.deb"
}

build_rpm() {
    rpmbuild -bb --quiet \
        --define "_topdir $out/rpm" --define "_rpmdir $out" \
        --define "_rpmfilename ${name}-${version}.$machine.rpm" \
        --define "app_version $tilde" --define "app_root $root" --define "app_source $PWD" \
        packaging/rpm/$name.spec
}

build_arch() {
    mkdir "$out/arch"
    cp packaging/arch/PKGBUILD packaging/arch/$name.install LICENSE "$out/arch/"
    # --nodeps: nothing is compiled here. pacman checks them on installing.
    (cd "$out/arch" && APP_VERSION=${version/-/} APP_ROOT=$root PACKAGER=$maintainer \
        PKGDEST=$out PKGEXT=.pkg.tar.zst BUILDDIR=$out/arch makepkg --force --nodeps)
}

for kind in "${kinds[@]}"; do
    case $kind in
        deb | rpm | arch) "build_$kind" ;;
        *) echo "unknown package kind '$kind'; use deb, rpm or arch" >&2; exit 2 ;;
    esac
done

echo
echo "Packages:"
find "$out" -maxdepth 1 -type f
