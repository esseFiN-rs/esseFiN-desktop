#!/usr/bin/env bash
# Lets cargo fetch the engine, https://github.com/esseFiN-rs/esseFiN-engine,
# which this repository's own token does not open while it is private. Ends with
# 1 when it cannot be read.
#
# While it is private it takes the secret ENGINE_KEY: a private SSH key whose
# public half is a deploy key of the engine's repository, for reading only. Once
# the engine is public nothing is needed.
set -eu

engine=${ENGINE:-https://github.com/esseFiN-rs/esseFiN-engine}
export GIT_TERMINAL_PROMPT=0
export GCM_INTERACTIVE=never
# Outside the checkout: the token that lies there is for that repository alone.
cd "${RUNNER_TEMP:-/tmp}"

can_read() {
    git ls-remote --exit-code "$engine" HEAD >/dev/null 2>&1
}

if can_read; then
    exit 0
fi
if [ -z "${ENGINE_KEY:-}" ]; then
    exit 1
fi

mkdir -p "$HOME/.ssh"
(umask 077 && printf '%s\n' "$ENGINE_KEY" > "$HOME/.ssh/engine")
# The key listed at https://api.github.com/meta.
echo "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl" > "$HOME/.ssh/engine_hosts"
git config --global core.sshCommand \
    "ssh -i '$HOME/.ssh/engine' -o IdentitiesOnly=yes -o UserKnownHostsFile='$HOME/.ssh/engine_hosts' -o StrictHostKeyChecking=yes"
git config --global "url.ssh://git@github.com/${engine#https://github.com/}.insteadOf" "$engine"
can_read
