# Packages programs that are already built. Run packaging/build.sh rpm, which
# passes in app_version, app_root and app_source.
%global debug_package %{nil}
%global _build_id_links none
%global __os_install_post %{nil}

Name:           wave3-app
Version:        %{app_version}
Release:        1
Summary:        Settings for the Elgato Wave:3 microphone
License:        MIT
URL:            https://github.com/Aster1630/wave3-app
Vendor:         AetherAssembly
Packager:       Aster (AetherAssembly) <support@aetherassembly.org>

# Loaded while running, so rpm can't find these by itself. Asked for by library
# name, because Fedora and openSUSE name the packages differently.
Requires:       libwayland-client.so.0()(64bit)
Requires:       libxkbcommon.so.0()(64bit)
Requires:       hicolor-icon-theme
Recommends:     libX11.so.6()(64bit)
Recommends:     libX11-xcb.so.1()(64bit)
Recommends:     libXcursor.so.1()(64bit)
Recommends:     libXi.so.6()(64bit)
Recommends:     libxkbcommon-x11.so.0()(64bit)
Recommends:     /usr/bin/pw-record
Recommends:     /usr/bin/wpctl
Recommends:     xdg-utils

%description
Change gain, Clipguard, low cut, headphone volume and monitor mix from a window,
the tray or the command line. Settings come back after unplugging the mic or
restarting. Works offline. Not affiliated with Elgato or Corsair.

%install
cp -a %{app_root}/. %{buildroot}/
install -Dm644 %{app_source}/LICENSE %{buildroot}/usr/share/licenses/%{name}/LICENSE

%post
# Let the logged-in user control a mic that is already plugged in.
udevadm control --reload || :
udevadm trigger --action=add --subsystem-match=usb --attr-match=idVendor=0fd9 || :

%postun
udevadm control --reload || :

%files
/usr/bin/wave3d
/usr/bin/wave3ctl
/usr/bin/wave3-gui
/usr/bin/wave3-tray
/usr/lib/udev/rules.d/70-wave3.rules
/usr/lib/systemd/user/wave3d.service
/usr/share/dbus-1/services/org.aetherassembly.Wave3.service
/usr/share/applications/org.aetherassembly.Wave3.desktop
/usr/share/icons/hicolor/*/apps/org.aetherassembly.Wave3.svg
%config(noreplace) /etc/xdg/autostart/wave3-tray.desktop
%license /usr/share/licenses/%{name}/LICENSE
