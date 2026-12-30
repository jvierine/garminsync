# garminsync

Garmin Connect IQ apps for running and ski touring, plus an optional Linux service for backing up your watch and exploring Garmin Connect exports.

[Watch apps](#watch-apps) · [Installation](#install-and-link-your-watch) · [Linux tools](#linux-tools) · [Development](#development)

## Watch apps

| [Tile Run](https://pikos.org/tilerun/) | [Skimo](https://pikos.org/skimo/) | [Mountain Run](https://pikos.org/mountainrun/) |
|:---:|:---:|:---:|
| [<img src="web/assets/tilerun/map.jpg" width="225" alt="Tile Run showing the nearest missing Tileinho in yellow">](web/assets/tilerun/map.jpg) | [<img src="docs/skimo.jpg" width="225" alt="Skimo showing contours, NVE runout and ascent rate">](docs/skimo.jpg) | [<img src="web/assets/mountainrun/map.jpg" width="225" alt="Mountain Run showing a trail route, slope shading and speed">](web/assets/mountainrun/map.jpg) |
| Find missing Tiles and Tileinhos and track new visits as you run. | Follow a ski route with contours, slope shading, vertical rate and five-minute peak speed. | Follow a trail route and track speed, ascent and descent. |
| [Download Tile Run](https://pikos.org/tilerun/#download) | [Download Skimo](https://pikos.org/skimo/#download) | [Download Mountain Run](https://pikos.org/mountainrun/#download) |

Screenshots from Garmin’s Forerunner 165 simulator use sample routes, readings and hazard markers. Select an image to enlarge it.

- **Tile Run** uses red outlines for Tiles and yellow markers for Tileinhos. [See the controls, map symbols and counting rules](docs/tile-run.md).
- **Skimo and Mountain Run** support GPX routes and shared hazard reports. [Read about map coverage and terrain limitations](web/README.md#terrain-and-reporting) before heading out.
- **Watch faces and data fields** are available in the [Pikos Garmin catalog](https://pikos.org/garmin).

## Install and link your watch

The beta apps install over USB and sync through Garmin Connect on your phone. You only need a computer for installation and app updates.

> [!IMPORTANT]
> If you previously enabled the Linux Tile Run plugin, run `garminsync tiles disable` before installing Tile Run. Otherwise the next USB backup can overwrite the connected app.

1. **Download** the app for your exact watch model using the links above.
2. **Install** by copying the downloaded `.PRG` file to `GARMIN/Apps` on the watch. Eject it and disconnect the cable.
3. **Link** by opening the app on your watch and signing in to its Pikos page on your phone. Enter the code displayed on the watch. Link each app separately.
4. **Check the map** outdoors with Garmin Connect connected. Wait for GPS and the map download before leaving phone coverage.

[Illustrated Tile Run setup](https://pikos.org/tilerun/#phone) · [Import existing coverage](https://pikos.org/tilerun/#kml) · [Plan an offline map](web/README.md#catalog-and-map-planner)

**Supported models** include Forerunner 165, 165 Music, 265, 265S, 570 (42 and 47 mm), 965 and 970, plus Venu 3, Venu 3S, vívoactive 5 and vívoactive 6. Forerunners use buttons. Touch controls on Venu and vívoactive are experimental.

**Forerunner 645 Music** has beta builds of Tile Run, Skimo and Mountain Run. Choose the Music model when downloading.

**Tile Run beta** also supports Forerunner 55, 170, 170 Music and 945, plus fēnix 6, 6S, 6 Pro, 6S Pro and 6X Pro using the same buttons as Forerunner. The vívoactive 4 has an experimental touch build for Tile Run. Choose the exact model at [Tile Run](https://pikos.org/tilerun/#download). The Forerunner 55 keeps nearby roads and local tile history on the watch, with worldwide history on Pikos. The standard 6 and 6S have limited space for roads and worldwide history.

## Linux tools

| Goal | Guide |
| --- | --- |
| Back up watch files automatically when you plug in over USB | [Install the Linux user service](docs/linux.md#install-on-arch-linux) |
| Search activities, sleep, heart rate and other data from Garmin Connect exports | [Import and query account archives](docs/linux.md#garmin-connect-account-archives) |
| Build personal maps locally for a Forerunner 165 without a Pikos account | [Legacy Tile Run USB plugin](docs/legacy-tile-run.md) |

[Sync only your watch](docs/linux.md#sync-only-your-watch) if you also connect other people’s watches.

Backups go to `/data/garmin/YYYY-MM-DD/`. The service runs while you’re logged in and reads from the watch by default. Keep backups and account exports private.

## Development

| Component | Start here |
| --- | --- |
| Tile Run, GPS recording and vector rendering | [TileRun.mc](tiles/source/TileRun.mc) |
| Skimo and Mountain Run | [Alpine.mc](web/watch/Alpine.mc) |
| Phone sync and watch controls | [Cloud.mc](web/watch/Cloud.mc) · [Touch.mc](web/watch/Touch.mc) |
| Watch models and Connect IQ builds | [build.py](web/build.py) · [Simulator tests](web/README.md#tile-run-simulator-tests) |
| Rust and SQLite web service | [Backend](web/src/main.rs) · [Build and deploy](web/README.md#build-and-deploy) |
| Linux USB backup and imports | [Rust CLI](src/main.rs) · [Installer](install.sh) |

With the Garmin SDK, device profiles and signing key configured, build all three apps for one model from the repository root.

```sh
PRODUCTS=run,ski,mountain python web/build.py fr165
```

To add a model, start with `MODELS` in [web/build.py](web/build.py), check the input controls and run the [Connect IQ simulator tests](web/README.md#tile-run-simulator-tests).

Run the Linux service and local tile tests from the repository root.

```sh
cargo test --locked
~/.local/share/garminsync/tiles/py/bin/python -m unittest discover -s tiles
```
