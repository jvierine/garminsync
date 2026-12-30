#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
remote() { /home/j/.local/bin/servers ssh pikos "$@"; }
test "$(remote hostname)" = vierinen
test "$(find downloads -name TILERUN.PRG | wc -l)" = 23
for name in SKIMO MTNRUN; do test "$(find downloads -name "$name.PRG" | wc -l)" = 13; done
for name in PIKOTIME VERTICAL PIKO12 VERT10; do test "$(find downloads -name "$name.PRG" | wc -l)" = 12; done
cargo build --locked --release
bash film/build.sh
tar -czf - assets downloads worker.py terrain.py -C deploy route.py tilerun.service tilerun-route.service tilerun-route.timer -C ../target/release tilerun -C ../../../tiles history.py tracks.py maps.py | remote 'set -eu
umask 077
mkdir -p ~/tilerun/cache ~/.config/systemd/user
cd ~/tilerun
tmp=$(mktemp -d)
trap "rm -rf -- $tmp" EXIT
tar xzf - -C "$tmp"
cp "$tmp"/*.service "$tmp"/*.timer ~/.config/systemd/user/
cp -r "$tmp"/{assets,downloads,*.py} .
install -m 700 "$tmp/tilerun" tilerun.new
mv tilerun.new tilerun
systemctl --user daemon-reload
systemctl --user enable tilerun.service tilerun-route.timer
systemctl --user restart tilerun.service
curl --retry 4 --retry-connrefused -fsS http://127.0.0.1:18774/tilerun/ >/dev/null
systemctl --user start tilerun-route.service tilerun-route.timer'

# A successful publish must serve the same builds that were tested locally.
sha256sum downloads/*/*.PRG | remote 'cd ~/tilerun && sha256sum --check --quiet'
