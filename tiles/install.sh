#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
dir="$HOME/.local/share/garminsync/tiles"
mkdir -p "$dir/plugin"
if [[ ! -x "$dir/py/bin/python" ]]; then
    uv venv --python 3.12 "$dir/py"
fi
uv pip install --python "$dir/py/bin/python" fitdecode==0.11.0 Pillow shapely requests
cp -r source resources manifest.xml monkey.jungle *.py "$dir/plugin/"
