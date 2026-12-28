#!/bin/bash
set -eu
cd "$(dirname "$0")"
units="$HOME/.config/systemd/user"
bin="$HOME/.local/bin"
cargo build --release --locked
if [[ -d "$HOME/.local/share/garminsync/tiles/plugin" ]]; then ./tiles/install.sh; fi
install -d "$bin" "$units"
install -m 755 target/release/garminsync "$bin/garminsync.new"
mv -f "$bin/garminsync.new" "$bin/garminsync"
install -m 644 garminsync.service "$units/"
systemctl --user daemon-reload
systemctl --user enable garminsync.service
systemctl --user restart garminsync.service
