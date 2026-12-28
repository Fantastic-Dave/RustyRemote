# Rusty Remote

<img src="app/ui/icon.png" width="96" alt="">

Control [qBittorrent](https://www.qbittorrent.org) and [Transmission](https://transmissionbt.com) from your phone or computer, and switch between servers with one touch. One app in Rust for Android, Windows and Linux, light on memory and battery.

> **This is an early, untested release.** It passes automatic tests against real qBittorrent and Transmission servers, but hardly anyone has used it yet. Try it on a server you don't mind making mistakes on first, and please [report problems](https://github.com/Fantastic-Dave/RustyRemote/issues).

![On a phone](docs/phone.png)
![On a computer](docs/computer.png)
![Colours and layouts](docs/looks.png)

## What it does

- **Any number of servers**, side by side. The app is blue while you control a qBittorrent and red for a Transmission, so you always know which one you're on. You can turn that off and use the theme's own colour.
- **Torrents:** find, filter, sort, choose several at once; start, stop, force, check, announce, queue, move, rename, limit, tag, categorise, remove. Details, files with priorities, trackers, web seeds and peers for each.
- **Adding:** magnet links, web addresses and .torrent files, with a look inside the file before you add it. Opens magnet links and .torrent files from other apps.
- **Server settings:** all of them, by name, with search.
- **qBittorrent extras:** search plugins, RSS feeds and download rules, categories, tags, torrent creator, logs.
- **Transmission extras:** bandwidth groups, labels, port test, blocklist.
- **API explorer:** every request either server understands, as a form. A test compares the list with qBittorrent's source code. There's also a page to write requests by hand.
- **Your look:** six sets of colours for day and night, one of them high contrast, and six layouts. On a computer the standard one is a dashboard in the manner of [VueTorrent](https://github.com/VueTorrent/VueTorrent); there are also cards, plain tables and more.
- **Made for a mouse, on a computer:** right-click anything for its menu, click to choose, Ctrl or Shift for several, and double-click for details. Keys: Enter details, Delete remove, F2 rename, Space start or stop, Ctrl+A choose all, Ctrl+N add, F5 refresh, Ctrl+1 to 9 change server.
- **Bad connections:** when a server drops out or goes quiet, the app says so, dims what's old, and comes back by itself. A slow server never holds up another one.
- **Slow mode**, statistics, and an updater.

Tested automatically with qBittorrent 4.6, 5.0, 5.1 and 5.3, and Transmission 3.0, 4.0 and 4.1. Features that a version doesn't have give a short message instead.

## Install

Everything is under [Releases](https://github.com/Fantastic-Dave/RustyRemote/releases).

| System | File |
| --- | --- |
| Android 8 or later | `android-universal.apk` works on every phone; `arm64-v8a` is smaller and right for nearly all of them |
| Windows 10 or later | `windows-x64-setup.exe`, or `arm64` or `x86`. The `portable` ones need no installing |
| Debian, Ubuntu, Mint, Raspberry Pi OS | `linux-amd64.deb`, `arm64.deb` or `armhf.deb`: `sudo apt install ./RustyRemote-….deb` |
| Other Linux | `linux-x86_64.tar.gz`, `aarch64` or `armv7`: unpack it and run `./install.sh` |

The Windows programs aren't signed with a paid certificate, so Windows may warn about an unknown publisher: choose More info, then Run anyway. There are no Apple versions.

On the server, turn on qBittorrent's web interface (Settings, Web UI) or Transmission's remote access, then add the server in the app.

## Keys on a computer

Ctrl+N adds a torrent, Ctrl+1 to 9 switch servers, Ctrl+L is slow mode, Ctrl+comma opens the tools, F5 refreshes, Esc goes back. Ctrl or Shift and a click choose several torrents; a right click opens the actions. You can drop .torrent files on the window.

## Privacy and passwords

The app talks to your servers and nothing else. Looking for updates on GitHub happens when you press the button; doing it daily is off until you turn it on. Updates are checked against GitHub's checksum before they're installed, and Android also checks the signature.

Passwords are kept in the app's own settings file. On Windows they're locked to your Windows account, on Android the file is private to the app, and on Linux only your own account can read it, though it isn't encrypted. Over plain HTTP a password can be read by others on the network, so use HTTPS or a VPN outside your home.

## Building

    cargo run --release -p rustyremote-app

That's all for a computer with Rust. For the rest, `.github/workflows/build.yml` has the exact steps for every platform. `android/package.sh` signs with the key in `KEYSTORE` and `KEYPASS`; Android only installs an update signed with the same key as the app it replaces, so keep that key safe and out of the repository.

| Path | What it does |
| --- | --- |
| `core/src/qbit.rs`, `trans.rs` | The two clients |
| `core/src/*.api`, `*.prefs` | Every request and every setting, as plain text |
| `core/src/update.rs` | The updater |
| `app/ui/` | The screens, in Slint |
| `app/src/` | What the screens do |
| `core/examples/live.rs` | Tests against a real server. It changes the server's data |
| `tests/stand-in.py` | Pretend servers with any number of torrents |

Every push and pull request builds and tries all files for Android, Windows and Linux. To publish a version, raise `version` in `Cargo.toml`, write what's new in `RELEASE.md`, push, and run the [Publish release](https://github.com/Fantastic-Dave/RustyRemote/actions/workflows/publish.yml) workflow (pushing a tag like `v1.2.3` does the same). It builds everything afresh, tests against real servers, signs the APKs and makes the release. It needs two repository secrets: `ANDROID_KEY`, the key file as base64, and `ANDROID_KEYSTORE_PASSWORD`. The updater finds the files by the ends of their names, and calls a pre-release untested.

## Licence

GPL-3.0, because Slint is used under the GPL. The fonts, Archivo and Barlow Semi Condensed, are under the Open Font License. This is an independent project, not made or endorsed by the qBittorrent or Transmission teams.
