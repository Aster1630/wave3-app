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
Requires:       dbus
Requires:       polkit
Requires:       systemd
Recommends:     libX11.so.6()(64bit)
Recommends:     libX11-xcb.so.1()(64bit)
Recommends:     libXcursor.so.1()(64bit)
Recommends:     libXi.so.6()(64bit)
Recommends:     libxkbcommon-x11.so.0()(64bit)
Recommends:     /usr/bin/pw-record
Recommends:     /usr/bin/wpctl
Recommends:     xdg-desktop-portal
Recommends:     xdg-utils

%description
Change gain, Clipguard, low cut, headphone volume and monitor mix from a window,
the tray or the command line. Settings come back after unplugging the mic or
restarting. Works offline. Not affiliated with Elgato or Corsair.

%install
cp -a %{app_root}/. %{buildroot}/
install -Dm644 %{app_source}/LICENSE %{buildroot}/usr/share/licenses/%{name}/LICENSE

%post
systemctl daemon-reload || :
# Make D-Bus notice the new service, and let the next request start it.
systemctl reload dbus.service || :
systemctl stop wave3-usbd.service || :

%preun
if [ $1 = 0 ]; then systemctl stop wave3-usbd.service || :; fi

%postun
systemctl daemon-reload || :

%files
/usr/bin/wave3d
/usr/bin/wave3ctl
/usr/bin/wave3-gui
/usr/bin/wave3-tray
%dir /usr/lib/wave3-app
/usr/lib/wave3-app/wave3-usbd
/usr/lib/systemd/system/wave3-usbd.service
/usr/share/dbus-1/system-services/org.aetherassembly.Wave3.Usb.service
/usr/share/dbus-1/system.d/org.aetherassembly.Wave3.Usb.conf
/usr/share/polkit-1/actions/org.aetherassembly.wave3.policy
/usr/lib/systemd/user/wave3d.service
/usr/share/dbus-1/services/org.aetherassembly.Wave3.service
/usr/share/applications/org.aetherassembly.Wave3.desktop
/usr/share/man/man1/wave3ctl.1*
/usr/share/icons/hicolor/*/apps/org.aetherassembly.Wave3.svg
%config(noreplace) /etc/xdg/autostart/wave3-tray.desktop
%license /usr/share/licenses/%{name}/LICENSE
