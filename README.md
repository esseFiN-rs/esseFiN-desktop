# esseFiN

Jellyfin, but with finesse: a native Jellyfin client in Material style, written
in Rust with [GPUI](https://github.com/zed-industries/gpui) and
[GPUI Kit](https://github.com/longbridge/gpui-kit). It looks and feels like
[sympHH](https://github.com/symphh-rs/symphh-player). Everything that is not a window
is in an engine of its own,
[esseFiN-engine](https://github.com/esseFiN-rs/esseFiN-engine), built on
[symphh-engine](https://github.com/symphh-rs/symphh-engine).

It is not affiliated with Jellyfin.

## Where it stands

This is the beginning of it. You can sign in to a server (by address, with a
password or with Quick Connect) and see your home page: what to go on with, the
rows you have set up, and your libraries. Libraries, search and the player are
not built yet, and the app says so where they will be.

What it has to be able to do in the end is in [docs/parity](docs/parity/README.md),
the whole design in [docs/superpowers/specs](docs/superpowers/specs/2026-12-31-essefin-design.md).

It is developed and tested on Linux with Wayland.

## Building it

With Rust 1.95 or newer:

    cargo run --release

Cargo fetches the engine from its own repository,
[esseFiN-engine](https://github.com/esseFiN-rs/esseFiN-engine). While that is
private, git has to be signed in to GitHub (`gh auth setup-git` does it) and
cargo has to use git for fetching:

    CARGO_NET_GIT_FETCH_WITH_CLI=true cargo run --release

To look around without a server of your own, clone the engine beside this
folder and run:

    scripts/try.sh

It starts a pretend server and the app with a profile that is thrown away.

To change the engine and the app together, let cargo take the engine from that
folder, in a `.cargo/config.toml` of your own (git ignores it):

    paths = ["../esseFiN-engine"]

| Variable | What it does |
| --- | --- |
| `ESSEFIN_PROFILE` | A folder for settings, sign-ins and pictures, in place of the usual ones |
| `ESSEFIN_WINDOW` | The size of the window, such as `1280x720` |
| `ESSEFIN_NO_SEARCH` | Set to anything: does not look for servers on the network |

## Licence

GPL-3.0-only. What comes from others is in [licenses.txt](licenses.txt).
