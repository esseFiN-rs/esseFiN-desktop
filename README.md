<p align="center"><img src="assets/essefin.svg" alt="" width="112"></p>

<h1 align="center">esseFiN</h1>

Jellyfin, but with finesse: a native Jellyfin client in Material style, written
in Rust with [GPUI](https://github.com/zed-industries/gpui) and
[GPUI Kit](https://github.com/longbridge/gpui-kit). It looks and feels like
[sympHH](https://github.com/symphh-rs/symphh-player), and plays with
[mpv](https://mpv.io). Everything that is not a window is in an engine of its own,
[esseFiN-engine](https://github.com/esseFiN-rs/esseFiN-engine), built on
[symphh-engine](https://github.com/symphh-rs/symphh-engine).

It is not affiliated with Jellyfin.

This is early software. It is developed and tested on Linux with Wayland. The
Windows and macOS builds are new and little tested: videos play in them, and HDR
films show in ordinary colours for now. Nobody has used the macOS build on a Mac of
their own yet, only on a rented one without a graphics card.

## What it does

- **Your server** by address or found on the network, with a password or with
  Quick Connect. Only a sign-in token is kept, in the system keychain or in a
  file only you can read.
- **Home** with what to go on with, what is next and what is new, in the rows
  and the order you have set up. It stands at once at the next start, as it was,
  while the server is asked for what has changed.
- **Libraries, favourites and search**, with sorting, filters, a grid or a list,
  and several items at once. What you like goes into collections and playlists, new
  ones too.
- **Pages for films, series, seasons, episodes, people, collections and
  playlists**, with versions, tracks, scenes, extras and media information.
- **A player on top of mpv** that plays the file itself wherever it can: quality,
  speed, audio and subtitle tracks, a second subtitle, timing, chapters, pictures
  on the seek bar, picture and sound settings with profiles, Up Next, skipping
  intros, and a small window that stays above the others. Subtitles come from the
  server, from your own files or from online providers.
- **Furigana**: the readings above the kanji in Japanese subtitles, always or only
  under the pointer, taken from the subtitle itself or from the dictionary you choose.
- **Watching together** (Jellyfin's SyncPlay): make or join a group on your server, and
  play, pause and seek are for everybody in it. If the connection is lost, the app
  goes back to the group by itself, or not, as you choose.
- **Two looks for the player**: a Material one, and a minimal one with everything
  along the bottom edge. Both can be larger, for televisions and touch screens. You
  choose in Settings, under Playback.
- **Your own mpv**: `mpv.conf`, `input.conf`, scripts and shaders, with pages to
  edit, find and look them up.
- **Colour** from the picture on the page or from a palette you choose, with
  light, dark and true-black themes.
- **Desktop integration** on Linux through MPRIS: media keys, panels and
  `playerctl`.
- **The screen stays on** while a video plays, and the computer awake.
- **Keyboard shortcuts** for everything common. Press F1 or ? in the app to
  list them. The arrow keys go from card to card.

Still to come: music, books and photos, looking up Japanese words while you watch,
live TV, remote control, and the server's own settings.

## Install

Download the installer for your system from the
[releases](https://github.com/esseFiN-rs/esseFiN-desktop/releases).

- **Linux** (x86_64): unpack the `.tar.gz` and run `./install.sh`. It installs for
  your user only, into `~/.local`, and adds esseFiN to the applications menu.
  `./install.sh --uninstall` removes it. To play videos it needs mpv's library,
  `libmpv.so.2`: package `mpv` on Arch, `libmpv2` on Debian 12, Ubuntu 24.04 and
  newer, `mpv-libs` on Fedora.
- **Windows** (x86_64): run the `-setup.exe`. It installs for your user only and
  needs no administrator rights. `essefin-windows-x86_64.exe` is the program alone,
  which runs without being installed. Both have mpv's library in them.
- **macOS** (Apple silicon): open the `.dmg` and drag esseFiN to Applications. It has
  mpv's library in it. The app is not signed with an Apple developer certificate, so
  macOS stops it the first time: then choose Open Anyway in System Settings, Privacy &
  Security.

Every change to the code is built as well. These links always give the newest build:
[Linux](https://github.com/esseFiN-rs/esseFiN-desktop/releases/download/latest/essefin-latest-linux-x86_64.tar.gz),
[Windows](https://github.com/esseFiN-rs/esseFiN-desktop/releases/download/latest/essefin-latest-windows-x86_64-setup.exe),
[macOS](https://github.com/esseFiN-rs/esseFiN-desktop/releases/download/latest/essefin-latest-macos-arm64.dmg).
They may have bugs that the numbered versions don't, and update themselves only to the
next numbered version.

### Updates

An installed copy updates itself. When it starts it asks GitHub for the list of
releases; a newer one is downloaded in the background, and the title bar shows how
much of it is here. It is installed the next time esseFiN starts, or right away if
you press **Restart to update**. esseFiN never closes by itself for it, so nothing
you are watching is interrupted. Turn it off in **Settings → Appearance → Update
automatically**. Nothing about you or your server is sent.

A copy it cannot replace, such as one from a package manager or one you built
yourself, only says that there is a newer version.

## Good to know

- **Jumping in long videos** goes to the nearest place before that the video can
  start from at once, usually a few seconds earlier. That is several times faster
  than going to the exact picture. If you want it exact, write `hr-seek=yes` into
  your mpv.conf (Settings, under mpv).
- **The small player under GNOME** and other Wayland desktops without the layer
  shell protocol is an ordinary window: pin it above the others with the desktop's
  own menu.

## Building it

With Rust 1.95 or newer, and on Linux the development packages for Wayland, X11
(xcb, xkbcommon), fontconfig and ALSA (`libasound2-dev` on Debian and Ubuntu):

    cargo run --release

Cargo fetches the engine from its own repository,
[esseFiN-engine](https://github.com/esseFiN-rs/esseFiN-engine).

A program built like this uses the mpv of your system: on macOS that of Homebrew
(`brew install mpv`), on Windows a `libmpv-2.dll` beside it. To put mpv's library into
the program, as the downloads have it, fetch it first:

    python3 packaging/macos/fetch-mpv.py target/mpv
    ESSEFIN_MPV=target/mpv cargo run --release

To look around without a server of your own, clone the engine beside this
folder and run:

    scripts/try.sh

It starts a pretend server and the app with a profile that is thrown away.

`packaging/linux/package.sh` and `packaging/macos/package.sh` make the same
installers as the release workflow from what `cargo build --release` made.

To change the engine and the app together, let cargo take the engine from that
folder, in a `.cargo/config.toml` of your own (git ignores it):

    paths = ["../esseFiN-engine"]

| Variable | What it does |
| --- | --- |
| `ESSEFIN_PROFILE` | A folder for settings, sign-ins and pictures, in place of the usual ones |
| `ESSEFIN_WINDOW` | The size of the window, such as `1280x720` |
| `ESSEFIN_NO_SEARCH` | Set to anything: does not look for servers on the network |
| `JELLYFIN_DISABLE_UPDATE_CHECK` | Set to anything: never looks for a newer version |

## Licence

GPL-3.0-only. What comes from others is in [licenses.txt](licenses.txt).
