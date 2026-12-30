# garminsync

[Tile Run](https://pikos.org/tilerun/#phone) offers watch downloads, account sync and a private coverage map. See the [web service guide](web/README.md).

## Skimo and Mountain Run

| [Skimo](https://pikos.org/skimo/) | [Mountain Run](https://pikos.org/mountainrun/) |
|:---:|:---:|
| [<img src="docs/skimo.jpg" width="275" alt="Skimo showing contours, NVE runout, ascent rate and five-minute peak speed">](docs/skimo.jpg) | [<img src="web/assets/mountainrun/map.jpg" width="275" alt="Mountain Run showing a trail route, slope shading, ascent rate and current speed">](web/assets/mountainrun/map.jpg) |
| Backcountry skiing · [Download SKIMO.PRG](https://pikos.org/skimo/#download) | Trail running · [Download MTNRUN.PRG](https://pikos.org/mountainrun/#download) |

These screenshots come from the [Forerunner 165 simulator](web/simulator.py).
The routes, readings and hazard markers are simulated. Click a screenshot to see it full size.

Both Garmin Connect IQ apps share the [map and activity code](web/watch/Alpine.mc),
[phone sync](web/watch/Cloud.mc) and [GPS recording logic](tiles/source/TileRun.mc).
The [build script](web/build.py) selects the sport, app ID and supported watch models.
To add a watch, start with `MODELS` and check the [touch controls](web/watch/Touch.mc).

To build both apps for a Forerunner 165 with the Garmin SDK and signing key configured,
run the following from the repository root.

```sh
cd web
PRODUCTS=ski,mountain python build.py fr165
```

See the [map planner and terrain guide](web/README.md#catalog-and-map-planner)
for GPX routes, slope layers and offline maps.

## Linux USB backup

A Linux desktop user service for a Garmin watch. Plug it in with a data cable
and wait for the backup completion notification. The watch can stay configured
for Garmin USB mode. No Garmin Connect account is involved.

The service checks USB devices every three seconds. For Garmin 091e:0003 it
temporarily detaches the serial driver, checks lock status and protocol A1050,
then requests file transfer. It recognizes the target watch as 091e:5150,
mounts it through the desktop's GVfs MTP backend, and backs up all files
visible in its single internal storage volume. Other models may need different
IDs or protocols. Use with one watch at a time. Avoid running another Garmin
USB client at the same time.

Each connection updates `/data/garmin/YYYY-MM-DD/` using the computer's local
date. The GARMIN folder and any other exposed files retain their paths.
rsync checks contents and replaces changed files without deleting missing ones.
An interruption can leave a partial day. Reconnect to finish it.
Unchanged files can be hard-linked between days, so treat backups as read-only.
By default no files are written to the watch. The service runs while logged in.

## Install on Arch Linux

Install stable Rust with Cargo, pkgconf, glib2, libusb, gvfs, gvfs-mtp, rsync and libnotify.
Run from this checkout as the desktop user, with the watch unplugged.

```sh
sudo install -d -m 0700 -o "$(id -un)" -g "$(id -gn)" /data/garmin
sudo install -m 0644 70-garminsync.rules /etc/udev/rules.d/
sudo udevadm control --reload
./install.sh
```

The udev rules grant the active local user access to the two Garmin USB IDs.
The installer puts the Rust binary in ~/.local/bin. Rerun it after
source changes. To inspect progress, run tests or stop automatic backups:

```sh
journalctl --user -u garminsync -f
cargo test --locked
systemctl --user disable --now garminsync.service
```

The temporary mode request is informed by the
[Garmin USB protocol notes and implementation](https://github.com/lubaretsi/georgian-for-garmin/blob/main/crates/core/src/garmin_usb.rs).
This watch responds to product request 254 and advertises A1050.

## Garmin Connect account archives

Request the full export from [Garmin](https://www.garmin.com/en-US/account/datamanagement/exportdata).
When the email arrives, download each ZIP and import it separately.

```sh
garminsync import ~/Downloads/export.zip
# Rebuild the index of a previously imported directory if needed
# garminsync reindex /data/garmin/connect/IMPORT_DIRECTORY
garminsync list sleep 2025-01-01 2025-12-31
garminsync list activities
garminsync list all 2025-01-01 2025-12-31
```

Each import creates a private timestamped directory under `/data/garmin/connect/`.
It preserves extracted files in `original/`, expands nested DI_CONNECT ZIPs
in `unpacked/`, and writes a file inventory in `files.jsonl`. The full account
export may include personal information unrelated to exercise. Keep it private.

The list command prints matching dated JSON records, one per line, across all
imports. Date bounds are inclusive. Importing overlapping archives can repeat
records. Categories are inferred from filenames and JSON keys, including
sleep, hrv, activities, daily, stress, body-battery, steps and heart-rate.
Only JSON files up to 512 MiB with recognized date fields contribute to the
index. Original FIT files are preserved without decoding. Check the inventory
for data outside the index. There is no direct Connect login or cloud polling.

## Optional Tile Run app for Forerunner 165

For the connected version, see the [Connect IQ simulator tests and interactive mode](web/README.md#tile-run-simulator-tests).

| Tileinhos (yellow) | Tiles (red) |
|:---:|:---:|
| ![Running with the nearest missing Tileinho outlined in yellow](docs/squadratinhos.png) | ![Running with missing Tiles outlined in red](docs/squadrats.png) |

Tile Run records a GPS run on the watch. The map is north up. Kilometres are
above the map. The blue dot is your position and the white arrow shows the
direction of mean GPS velocity over the last 30 seconds. It needs at least
three seconds and eight metres of displacement. The heading resets after a GPS gap.

- Tile Run uses physical buttons only. It ignores touchscreen gestures.
- Blue READY means GPS is locked but recording has not started. Green RUNNING
  means recording is active. Orange PAUSED means recording is stopped temporarily.
- Press START after GPS lock to run. START pauses or resumes.
  While recording, press BACK (bottom right) to alternate between framing
  your location with the nearest missing Tile or Tileinho.
  When paused, BACK saves and shows distance and both new tile counts.
  Press BACK or START to exit the summary.
- On the Forerunner 165, a new Tileinho triggers one vibration and a message tone. A new Tile
  triggers two pulses and a success tone. When you collect both at once,
  both counters advance and only the Tile alert plays. Revisiting a tile
  during the same run is silent.
- Red outlines show missing Tiles. Auto zoom fits you and the nearest
  missing Tile, marked with a heavier outline. UP and DOWN zoom manually
  around you. BACK restores auto zoom and switches targets during a run. Hold UP for the map legend.
- A yellow square marks the nearest missing Tileinho. Tileinho gives straight-line
  distance in metres to a point at least 5 m inside every edge, rounded up.
  Both tile sizes use this margin independently for live counts and alerts.
  A corner approach must clear both edges. The margin reduces false positives
  from GPS drift but cannot guarantee credit on Squadrats.com. Distance does not account
  for terrain, private land, fences or waterways. Yellow dots mark missing
  Tileinhos in the vector overview. Green dots mark new hits. Counters are new
  Tiles / new Tileinhos in this recording.
- The plugin selects the ten latest distinct GPS tracks and skips tracks
  already covered. Each area is centred on a track's bounds or, for routes
  wider than one area, its final GPS point.
  Each spans 12 by 12 zoom-14 tiles (around 10 km across near Tromsø).
  Recording continues outside coverage. Reconnect after saving to refresh history.

The grid uses Web Mercator at zoom 14 and 17, with 8 by 8 children per parent.
By default coverage is estimated from recorded FIT positions in local backups and imported
Garmin archives. No points are interpolated. Other sources, deleted activities,
GPS errors and service filtering can cause differences from Squadrats.com.
No account access or automatic upload is involved.

### Setup

Install the regular service, uv, OpenSSL and Java 17. Use the
[Connect IQ SDK](https://developer.garmin.com/connect-iq/sdk/) and the fr165
device profile from SDK Manager. Place or symlink the SDK under
`~/.local/share/garminsync/tiles/sdk` with the compiler at `sdk/bin/monkeyc`.
Java can also live in `jre/bin` under that same tiles directory. The local
signing integration uses `~/src/login/uit_vault.py` and GNOME Keyring to
protect a persistent 4096-bit developer key. Alternatively set
`GARMIN_DEVELOPER_KEY` to an existing protected PKCS#8 DER key path in both
the shell and service environment. Keep the signing key and generated PRG private.

```sh
./tiles/install.sh
# Legacy offline build only. This replaces the phone-connected app.
garminsync tiles enable
garminsync tiles status
# Optional manual rebuild without writing to the watch
garminsync tiles build
# To stop updates without uninstalling the existing app
garminsync tiles disable
```

After enabling, connect the watch and wait for the map sync notification
before unplugging. The service finishes its backup first. It only writes
`GARMIN/Apps/TILERUN.PRG` on a matching watch, checks the previous file and
verifies the copy. A failed map update leaves the backup complete.
The watch processes the app when disconnected. Reinstalling garminsync from
this checkout refreshes an installed plugin without changing its enabled state.

### Choose tile history

Download an all-time KML from the [Squadrats map](https://squadrats.com/map).
Use the file as a baseline and add future activities automatically, or choose
one source. Check the current mode with the first command.

```sh
garminsync tiles history
garminsync tiles history combined ~/Downloads/squadrats-YYYY-MM-DD.kml
garminsync tiles history kml
garminsync tiles history garmin
garminsync tiles history combined
```

Replace the example filename with your export. KML and combined modes accept a
new file or reuse the last private copy. The importer reads both polygon layers
including holes, skips yard overlays and checks declared totals. KML alone
keeps coverage fixed. Combined mode adds entire Garmin activities whose last
GPS sample is later than the original file modification time. Use a fresh
download after your latest expedition appears online. Reimport a new export
to reconcile later differences. Garmin-only mode uses all indexed FIT tracks.

The selection applies at the next USB backup. All modes still use recent
Garmin tracks for map locations unless you supply a centre. History files stay
in the private Tile Run directory. No Squadrats login is needed by the service.

### Map data and configuration

Default maps are vectors drawn by the watch at all six zoom levels. The
computer clips roads, paths and water to cells and simplifies their geometry.
Each cell has one coordinate stream shared across zooms. Zooming out skips
smaller features. The only bitmap in this build is the launcher icon.

Map data comes from [© OpenStreetMap contributors](https://www.openstreetmap.org/copyright)
under ODbL. The Overpass API receives a padded regional bounding box when
the local 30-day map cache needs refreshing. FIT files stay local. Mint paths
include cycleways and footpaths. Wider light lines show roads.

Optional keys in `~/.local/share/garminsync/tiles/settings.json` are independent.

- `"center": [latitude, longitude]` selects one area, useful before travel.
- `"mbtiles": "/absolute/path/map.mbtiles"` uses an offline-authorized
  OpenCycleMap raster pack with zoom 14 TMS tiles covering all selected areas.
  Check [Thunderforest licensing](https://www.thunderforest.com/terms/).
  This plugin does not scrape the online tile service.
- `"kml": "/absolute/path/visited.kml"` replaces the local coverage estimate
  with a static snapshot in legacy configurations. Use the history command
  above to manage the snapshot and mode together.

Run tests with `cargo test --locked` and
`~/.local/share/garminsync/tiles/py/bin/python -m unittest discover -s tiles`.
