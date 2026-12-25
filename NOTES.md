**First release, untested.** It passes automatic tests against real servers, but nobody has used it day to day yet. Please try it on a server you don't mind making mistakes on.

Control qBittorrent and Transmission from Android, Windows and Linux, and switch between servers with one touch.

Six sets of colours for day and night, and five layouts. When a server drops out or is slow, the app says so and comes back by itself.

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
