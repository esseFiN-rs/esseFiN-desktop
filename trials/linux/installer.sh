#!/bin/sh
# On a bare system: installs esseFiN, does what the installer says, and installs it again.
# BEFORE gets the system ready, YES answers its package manager.
set -eu

sh -c "$BEFORE" > /tmp/log 2>&1 || { echo "not ready: $?"; tail -20 /tmp/log; exit 1; }
echo "== $(sed -n 's/^PRETTY_NAME=//p' /etc/os-release), $(ldd --version 2>&1 | head -1)"

if ! said=$(archive/install.sh 2>&1); then
    echo "$said"
    # Only where it could not start whatever is installed.
    ldd archive/essefin 2>&1 | grep 'GLIBC_.*not found'
    [ ! -e "$HOME/.local/bin/essefin" ]
    exit 0
fi
echo "$said"
command=$(echo "$said" | sed -n 's/^  \(sudo .*\)/\1/p')
if [ -n "$command" ]; then
    echo "== $command"
    # (zypper wants its yes before what it installs.)
    sh -c "$(echo "$command" | sed 's/zypper/& --non-interactive/') $YES" > /tmp/log 2>&1 || { tail -20 /tmp/log; exit 1; }
    said=$(archive/install.sh 2>&1)
    echo "== again: $said"
fi
"$HOME/.local/bin/essefin" --version
if echo "$said" | grep -q 'missing here\|not found here'; then
    echo "It still misses something."
    exit 1
fi
