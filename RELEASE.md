**Early version, untested.** It passes automatic tests against real servers, but it has had little day-to-day use yet. Please try it on a server you don't mind making mistakes on.

## New in 0.2.0, mostly for computers
- **Right-click menus** on torrents, files, trackers, peers, servers and the empty space, with all of a torrent's actions, categories and tags in them
- **A new standard layout** in the manner of VueTorrent: a side panel with speeds, a graph, totals and filters, buttons along the top, and torrents with their facts and coloured tags. The old table is still there under Layout
- **Details open below the list** and follow what you click; drag the edge to make them bigger. Forms open as dialogs
- Click to choose, Ctrl or Shift for several, double-click for details, and keys: Enter, Delete, F2, Space, Ctrl+A, arrows
- Filters add up: a status, a category, a tag and a tracker at once
- Table: more room for names. And "1 torrents" is now "1 torrent"

## Which file
- **Android 8 or later:** `android-arm64-v8a.apk` for nearly every phone, or `android-universal.apk` if you're not sure
- **Windows 10 or later:** `windows-x64-setup.exe`. Also for ARM64 and 32-bit, and as portable programs
- **Debian, Ubuntu, Mint, Raspberry Pi OS:** the `.deb` for `amd64`, `arm64` or `armhf`
- **Other Linux:** the `.tar.gz` for `x86_64`, `aarch64` or `armv7`

The Windows programs aren't signed with a paid certificate, so Windows may warn about an unknown publisher.

## Tested automatically
- Servers: qBittorrent 4.6.7, 5.0.4, 5.1.4 and 5.3.2; Transmission 3.00, 4.0.6 and 4.1.5
- Android 8 and 15 in an emulator, and installing, updating and removing on Windows x64
- Not run at all: the ARM and 32-bit programs. They build, but nobody has started them yet
