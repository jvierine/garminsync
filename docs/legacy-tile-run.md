# Legacy Tile Run USB plugin for Forerunner 165

[Back to garminsync](../README.md) · [Linux backup setup](linux.md) · [Tile Run controls](tile-run.md)

> [!WARNING]
> This plugin rebuilds `TILERUN.PRG` on your computer and can overwrite the
> phone-connected Tile Run app on your next backup. To switch to phone sync,
> run `garminsync tiles disable` first, then [install Tile Run from Pikos](https://pikos.org/tilerun/#phone).
> Regular USB backups can stay enabled.

## How the plugin selects maps

The plugin selects the ten latest distinct GPS tracks and skips tracks
already covered. Each area is centred on a track's bounds or, for routes
wider than one area, its final GPS point.
Each spans 12 by 12 zoom-14 tiles (around 10 km across near Tromsø).
Recording continues outside coverage. Reconnect after saving to refresh history.

The grid uses Web Mercator at zoom 14 and 17, with 8 by 8 children per parent.
By default coverage is estimated from recorded FIT positions in local backups and imported
Garmin archives. No points are interpolated. Other sources, deleted activities,
GPS errors and service filtering can cause differences from Squadrats.com.
No account access or automatic upload is involved.

## Setup

Install the [Linux backup service](linux.md), uv, OpenSSL and Java 17. Use the
[Connect IQ SDK](https://developer.garmin.com/connect-iq/sdk/) and the fr165
device profile from SDK Manager. Place or symlink the SDK under
`~/.local/share/garminsync/tiles/sdk` with the compiler at `sdk/bin/monkeyc`.
Java can also live in `jre/bin` under that same tiles directory. The local
signing integration uses `~/src/login/uit_vault.py` and GNOME Keyring to
protect a persistent 4096-bit developer key. Alternatively set
`GARMIN_DEVELOPER_KEY` to an existing protected PKCS#8 DER key path in both
the shell and service environment. Keep the signing key and generated PRG private.

Run from the repository root.

```sh
./tiles/install.sh
# Legacy offline build only. This replaces the phone-connected app.
garminsync tiles enable
garminsync tiles status
```

After enabling, connect the watch and wait for the map sync notification
before unplugging. The service finishes its backup first. It only writes
`GARMIN/Apps/TILERUN.PRG` on a matching watch, checks the previous file and
verifies the copy. A failed map update leaves the backup complete.
The watch processes the app when disconnected. Reinstalling garminsync from
this checkout refreshes an installed plugin without changing its enabled state.

| Optional task | Command |
| --- | --- |
| Rebuild without writing to the watch | `garminsync tiles build` |
| Stop updates and leave the existing app installed | `garminsync tiles disable` |

## Choose tile history

Download an all-time KML from the [Squadrats map](https://squadrats.com/map).
Check the current mode with `garminsync tiles history`, then choose one command.

| Coverage source | Command |
| --- | --- |
| Start with a fresh export and add future Garmin activities | `garminsync tiles history combined ~/Downloads/squadrats-YYYY-MM-DD.kml` |
| Use only the saved export | `garminsync tiles history kml` |
| Use only Garmin activities | `garminsync tiles history garmin` |
| Combine the saved export with later Garmin activities | `garminsync tiles history combined` |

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

## Map data and configuration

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
