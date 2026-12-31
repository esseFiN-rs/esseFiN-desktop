#!/usr/bin/env bash
# Tries esseFiN with a pretend server, away from your own settings and sign-ins:
#
#   scripts/try.sh            a new profile, thrown away at the end
#   scripts/try.sh <folder>   a profile that is kept in this folder
#
# Sign in as "demo" with an empty password, at the address this prints. FAKE_MORE=1 gives the
# server more to show. Both stop when the window is closed.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
# The pretend server is in the engine's repository.
engine=${ESSEFIN_ENGINE:-}
for place in "$here/../esseFiN-engine" "$here/../essefin-engine"; do
    [ -n "$engine" ] || [ ! -d "$place" ] || engine=$place
done
if [ -z "$engine" ]; then
    echo "It needs the engine's repository beside this one:" >&2
    echo "  git clone https://github.com/esseFiN-rs/esseFiN-engine \"$here/../esseFiN-engine\"" >&2
    exit 1
fi
(cd "$engine" && cargo build -q -p fake-server)
(cd "$here" && cargo build -q)
built() {
    (cd "$1" && cargo metadata --format-version 1 --no-deps --offline) | sed -E 's/.*"target_directory":"([^"]*)".*/\1/'
}

notes=$(mktemp -d)
profile=${1:-$notes/profile}
: >"$notes/server"
"$(built "$engine")/debug/fake-server" 0 2>"$notes/server" &
server=$!
trap 'kill "$server" 2>/dev/null; rm -rf "$notes"' EXIT

for _ in $(seq 50); do
    address=$(grep -oE '127\.0\.0\.1:[0-9]+' "$notes/server" | head -1) && break
    sleep 0.1
done
echo "The pretend server is at ${address:?it did not start}. Sign in as demo, without a password."
ESSEFIN_PROFILE=$profile ESSEFIN_NO_SEARCH=1 JELLYFIN_DISABLE_UPDATE_CHECK=1 "$(built "$here")/debug/essefin"
