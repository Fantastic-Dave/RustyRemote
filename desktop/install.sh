#!/bin/sh
# Installs Rusty Remote for the current person. Run with "remove" to take it off again.
set -e
B="$HOME/.local/bin"; A="${XDG_DATA_HOME:-$HOME/.local/share}"; I="$A/icons/hicolor/256x256/apps"
if [ "$1" = remove ]; then rm -f "$B/rustyremote" "$A/applications/RustyRemote.desktop" "$I/rustyremote.png"; echo "Rusty Remote is removed. Its settings are still in $A/RustyRemote."; exit; fi
cd "$(dirname "$0")"; mkdir -p "$B" "$A/applications" "$I"
install -m 755 rustyremote "$B/rustyremote"; install -m 644 rustyremote.png "$I/rustyremote.png"
sed "s|^Exec=.*|Exec=\"$B/rustyremote\" %U|" RustyRemote.desktop > "$A/applications/RustyRemote.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$A/applications" || true
echo "Rusty Remote is installed. Find it in your applications menu."
