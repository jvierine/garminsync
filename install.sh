#!/bin/bash
set -eu
cd "$(dirname "$0")"
app="$HOME/.local/share/garminsync"
units="$HOME/.config/systemd/user"
install -d "$app" "$units"
uv venv --allow-existing --python /usr/bin/python --system-site-packages "$app/venv"
uv pip install --python "$app/venv/bin/python" pyusb==1.3.1
install -m 644 garmin_usb.py garminsync.py "$app/"
install -m 644 garminsync.service "$units/"
systemctl --user daemon-reload
systemctl --user enable garminsync.service
systemctl --user restart garminsync.service
