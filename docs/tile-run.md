# Tile Run

[Back to garminsync](../README.md) · [Install and link your watch](https://pikos.org/tilerun/#phone) · [Import coverage](https://pikos.org/tilerun/#kml)

Tile Run records a GPS run and points you towards unvisited grid squares.
Each red **Tile** contains 8 × 8 yellow **Tileinhos**. Both sizes count on
every run, whichever target you choose.

| Tileinhos | Tiles |
|:---:|:---:|
| ![Nearest missing Tileinho outlined in yellow](squadratinhos.png) | ![Missing Tiles outlined in red](squadrats.png) |

## Record a run

Wait for GPS outdoors. Blue **READY** means you can start. Green **RUNNING**
means recording is active. Orange **PAUSED** means recording has stopped temporarily.

| Action | Forerunner | Venu and vívoactive, experimental |
| --- | --- | --- |
| Start, pause or resume | Press START | Tap the top half |
| Switch target and restore auto zoom while running | Press BACK, bottom right | Tap the bottom half |
| Zoom manually around your position | Press UP or DOWN | Swipe up or down |
| Save while paused | Press BACK | Touch and hold |
| Exit the saved summary | Press BACK or START | Tap the screen |

Forerunners ignore touchscreen gestures. Hold UP on the Forerunner 165 to
open the legend. On touch models, tap the lower half before starting.

The saved summary shows distance and both new tile counts. With the
phone-connected app, wait for **Synced** before exiting. If the upload is
queued, reopen Tile Run with Garmin Connect connected. For the
[legacy USB plugin](legacy-tile-run.md), reconnect the watch to your computer
after saving to refresh history.

## Read the map

The map is north up. Distance travelled in kilometres appears above the map.

| Symbol | Meaning |
| --- | --- |
| Blue dot | Your GPS position |
| White arrow | Direction of mean GPS velocity over the last 30 seconds |
| Red outlines | Missing Tiles. The heavier outline marks the nearest one. |
| Yellow dots | Missing Tileinhos in the overview |
| Yellow square | Nearest missing Tileinho |
| Green dots | Tileinhos collected on this run |
| `+2 / +3` | Two new Tiles and three new Tileinhos in this recording |

Auto zoom frames your location and the selected target. The arrow needs at
least three seconds and eight metres of displacement. It resets after a GPS gap.

## How visits count

Tile Run uses the Web Mercator grid at zoom 14 for Tiles and zoom 17 for
Tileinhos. The watch checks each size independently. A GPS fix must be at
least **5 m inside every edge** to count. Near a corner, you must clear both
edges. A fix near an internal Tileinho boundary can still earn the larger Tile.

The Tileinho distance is the straight-line distance to the nearest point
that meets this margin, rounded up to whole metres. It ignores terrain,
property boundaries, fences and waterways. GPS drift and filtering can
produce different counts on other services.

A new Tileinho triggers one vibration. A new Tile triggers two pulses.
Watches that support tones also play a message tone or a success tone,
respectively. If you collect both at once, the watch plays only the Tile
alert and increments both counters. Revisiting a square during the same run
is silent.
