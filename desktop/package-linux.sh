#!/bin/bash
# Wraps a built Linux program as .tar.gz and .deb: package-linux.sh <rust triple> <name for the archive> <Debian's name>
set -euo pipefail
cd "$(dirname "$0")/.."; T=$1; N=$2; D=$3; V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); O=target/dist; W=target/linux-$N; rm -rf "$W"; mkdir -p $O "$W/RustyRemote-$V" "$W/deb/DEBIAN"
X="$W/RustyRemote-$V"; cp target/$T/release/RustyRemote "$X/rustyremote"; cp app/ui/icon.png "$X/rustyremote.png"; cp desktop/RustyRemote.desktop desktop/install.sh LICENSE "$X/"; chmod 755 "$X/rustyremote" "$X/install.sh"
tar -C "$W" --owner=0 --group=0 -czf "$O/RustyRemote-$V-linux-$N.tar.gz" "RustyRemote-$V"
P="$W/deb"; install -Dm755 "$X/rustyremote" "$P/usr/bin/rustyremote"; install -Dm644 app/ui/icon.png "$P/usr/share/icons/hicolor/256x256/apps/rustyremote.png"; install -Dm644 desktop/RustyRemote.desktop "$P/usr/share/applications/RustyRemote.desktop"; install -Dm644 LICENSE "$P/usr/share/doc/rustyremote/copyright"
cat > "$P/DEBIAN/control" <<C
Package: rustyremote
Version: $V
Architecture: $D
Maintainer: Fantastic-Dave <Fantastic-Dave@users.noreply.github.com>
Installed-Size: $(du -sk "$P/usr" | cut -f1)
Depends: libc6 (>= 2.31), libfontconfig1, libxkbcommon0, xdg-utils
Recommends: libxkbcommon-x11-0, libwayland-client0, xdg-desktop-portal
Section: net
Priority: optional
Homepage: https://github.com/Fantastic-Dave/RustyRemote
Description: Remote control for qBittorrent and Transmission
 Watches and controls torrents on any number of qBittorrent and
 Transmission servers.
C
dpkg-deb --root-owner-group --build "$P" "$O/RustyRemote-$V-linux-$D.deb" >/dev/null; ls -la $O
