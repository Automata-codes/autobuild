#!/bin/sh
# Autobuild web UI launcher (P2 ttyd replacement).
# Binds loopback by default; set AUTOBUILD_WEB_ADDR=0.0.0.0 only with
# AUTOBUILD_WEB_TOKEN set (non-loopback without a token is refused).
# Point the Cloudflare tunnel/public route at this port instead of the
# old ttyd :7681 to retire the terminal-emulator surface.
set -eu
cd "$(dirname "$0")/.."
cargo build --release --features http
export AUTOBUILD_WEB_ADDR="${AUTOBUILD_WEB_ADDR:-127.0.0.1}"
export AUTOBUILD_WEB_PORT="${AUTOBUILD_WEB_PORT:-7677}"
exec ./target/release/autobuild web "$@"
