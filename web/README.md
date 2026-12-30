# Pikos Garmin apps

[Install Tile Run](https://pikos.org/tilerun/#phone) for account sync, maps and run recording. The public beta updates the original Tile Run app ID using TILERUN.PRG. Stop the legacy desktop map builder with `garminsync tiles disable` before upgrading. It would overwrite the connected version. Regular USB backup can stay enabled.

The public build requires no local map generator. Run `PRODUCTS=run python build.py` for model-specific beta downloads or `python build.py --store ~/Downloads/TileRun-ConnectIQ` for a signed Connect IQ archive containing all supported models. Both builds use the same sources, app ID and developer key. The store export contains no personal history or account credentials.

Use Test sync while idle and reopen Tile Run. Success requires a newer authenticated report. The dashboard summarizes sync status and world history.

A saved map opens at its center before GPS arrives. With Garmin Connect online, all three apps refresh the map near its edge or outside it. The selection and GPX remain on Pikos. Only one active region is cached on the watch.

Choose the exact model, copy the PRG to GARMIN/APPS, eject and launch it. Create a Tile Run account, enter the one-time watch code with Garmin Connect connected. Press START or tap the upper half on a touch model to record while GPS and the map load. A map preview never counts as a visit. Save a run and wait for Synced before exiting. If the upload fails, reopen with a connection to retry.

## Catalog and map planner

[Watch faces and data fields](https://pikos.org/garmin) has downloads for 12 variants of Forerunner, Venu and vívoactive watches. Select the exact model. Pikos Time has 12 and 24 hour builds. Vertical Rate has 10 and 30 second smoothing presets. Install only one preset per component. All builds are USB sideloads.

* [Tile Run](https://pikos.org/tilerun/) shows missing Tiles and Tileinhos.
* [Skimo](https://pikos.org/skimo) records alpine skiing with the backcountry subtype.
* [Mountain Run](https://pikos.org/mountainrun) records trail running.

Each sport has a standalone landing page with a video captured in Garmin’s Forerunner 165 simulator and Google or local sign-in. Link each activity app separately to one account. Each mode has a separate plan. Selecting a new area on the map automatically replaces the previous selection. Open the watch app while connected and check the map before leaving coverage. Each app caches one active region. Connectivity, memory and map service availability affect downloads.

Both mountain apps show ascent, descent, signed vertical rate in metres/hour over up to 30 seconds and speed in km/h on the map. Skimo stays on the map during recording and shows the fastest recorded speed in the last five minutes of elapsed time as $v_{pk}$ in km/h. Paused time ages out older readings. Mountain Run shows current speed. The map shows a positive climb rate in mint and a negative descent rate in blue after at least five seconds of altitude readings. Pausing shows distance, total climb, descent and peak speed for the entire activity in km/h. The same totals remain visible after saving. In Mountain Run, BACK during recording switches between statistics and map. UP and DOWN zoom. Touch variants use vertical swipes to zoom. In Mountain Run, tap below to change pages. GPX imports accept one continuous track or route. The private library stores up to 100 simplified paths per user, up to 240 points each. The entire route must fit inside a fixed region. Use the original GPX for navigation.

### Skimo routes and terrain

Choose **Draw route**, name the route, then tap the map to add points. Drag points to adjust the path or use Undo. Distances follow straight segments between points. Select a saved route in the **Route library** to centre the watch area on it.

Drawn routes and imported GPX tracks start private. **Share route** makes the name and path available to all signed-in Skimo users. Check the endpoints for private locations first. **Stop sharing** removes the route from other users’ saved plans. Previously downloaded copies can remain offline.

For Norway and Svalbard, select **Norway · Varsom / Regobs**. Zoom in and toggle slope steepness and avalanche runout independently over the Kartverket topographic map. The browser requests the visible extent from [NVE](https://gis3.nve.no/arcgis/rest/services/wmts/Bratthet_med_utlop_2024/MapServer). These view options are separate from the watch terrain selection. See the [Varsom guide](https://www.varsom.no/snoskred/snoskredskolen/skredterreng/bratthet-og-utlopsomradekart/) for the model’s limitations.

### Skimo map sync

Link Skimo once. Automatic updates are on by default. Open Skimo outdoors with Garmin Connect connected to the internet. The watch requests a map at the GPS fix and refreshes near the boundary while Skimo is open. Before a fix, the saved map opens at its centre without a position marker. Download before leaving coverage. A new download can replace local layers before all replacements arrive.

Select Small, Medium or Large for a square of 32, 64 or 96 zoom-17 cells. Regional uses 768 cells per side, approximately 81 km across at Tromsø. Its ground width varies with latitude. Update Skimo before selecting it. The overview includes selected major roads, tracks, trails, coastline and contours. Elevation uses zoom 9. The 768 × 768 terrain sample grid is eight times coarser in each direction than Large. Narrow features and steep slopes can disappear. Use a detailed local map for route decisions.

The website estimates the encoded size and displays the last watch report, including storage warnings. Check each layer and the report time. A saved plan is confirmed only after the watch returns its map ID and layer status. Older builds require an update for smaller downloads and confirmation.

### Terrain and reporting

The optional Norwegian layer uses [NVE Bratthet med utløp](https://gis3.nve.no/arcgis/rest/services/wmts/Bratthet_med_utlop_2024/MapServer), simplified to a 768 pixel square. Blue shades show modelled runout. The separate global layer estimates slope from [Mapzen elevation](https://registry.opendata.aws/terrain-tiles/) on a zoom-12 grid with a one-pixel border and latitude-adjusted spacing. See [provider credits](assets/terrain-credits.txt). OpenStreetMap supplies road and trail vectors. Neither model can establish that travel is safe. Missing data, terrain smoothing and outdated reports can hide hazards. Consult current local guidance and the [Varsom bulletin](https://www.varsom.no/snoskred/).

The watch receives vector roads, paths and water polygons. Skimo and Mountain Run receive non-overlapping terrain rectangles packed into 3-byte records in 32-by-32 quadrants. Adjacent equal-class spans merge vertically. The browser draws the same classified regions as SVG paths. Earlier builds use the original terrain endpoints for compatibility. The browser background uses OpenStreetMap tiles.

Publishing a report shares its location, type and date. The author can withdraw it. Other users can confirm or dispute it. Both mountain apps share the same yellow warning triangles. Mark a spot anywhere on the web map. Panning loads the newest 500 reports in view independently of any pinned area. Each watch receives the newest 100 within its downloaded area. Select a marker in the planner to check its type and disputes. Skimo reports remain until withdrawn or the author deletes their account. Mountain Run and older clients publish 30-day reports. Offline copies reflect the last sync.

## Sign-in

Create a custom username and password or continue with Google. If you already have a username, sign in with it first and select **Link Google** on your dashboard. Signing in directly with a new Google identity creates a separate account. Each Google identity can belong to only one Tile Run account. Linked accounts keep their original password login.

The service uses the public Google web client ID in TILERUN_GOOGLE_CLIENT_ID. Authorize https://pikos.org as a JavaScript origin. The Google Identity Services popup returns a signed ID token. Each ten-minute browser challenge is consumed once and bound to the existing session when linking. The server verifies the signature, issuer, audience, expiry and nonce before storing a hash of Google's stable subject identifier. It does not persist ID tokens, email addresses or Google profile information. Account deletion removes the association.

## Tile Run high scores

[High scores](https://pikos.org/tilerun/#scores) ranks registered runners by Tiles, Tileinhos, Ubertile and Ubertileinho. The last two rank the side length of the largest fully visited square of Tiles and Tileinhos respectively. [Account](https://pikos.org/tilerun/#settings) lets you edit your generated display name or hide your scores.

Total coverage includes KML snapshots and older watch uploads. Best activity and Best this week count distinct visits within each activity, including familiar cells. Each category has an independent maximum. The week starts Monday at 00:00 UTC. Undated activities count only toward all-time records. Reimport individual GPX or FIT activities to recover historical records.

New watch builds preserve offline activity boundaries. The backend assembles batches by watch and start time, stores weekly maxima and removes completed batches. Unfinished batches expire after 30 days. The server keeps the coverage grid for navigation.

## Private activities and video

[Activities](https://pikos.org/tilerun/#activities) opens the latest run. Account → Setup contains pairing and downloads. Account → Import accepts FIT or GPX to restore older routes. KML snapshots contain coverage only. New Tile Run builds sample at five seconds and thin to at most 241 points for offline upload. History stores a simplified route privately, up to 1,500 points per activity. Removing a replay from history leaves coverage and personal bests intact.

Drag the preview slider to inspect the route before export. During export, the preview updates and the progress bar tracks encoded frames. Create a 30-second portrait MP4 (720 × 1280, 30 fps, H.264, optional AAC). The browser does the rendering and encoding. No video is sent to Pikos. The watch view uses the Forerunner frame and reconstructs the map from the route. Arcade adds pixel graphics and sound effects. Follow shows 8½ Tileinhos across. Yellow marks newly visited Tileinhos, teal shows earlier visits, and orange outlines a newly visited Tile. The film includes pikos.org/tilerun and map attribution. Trim removes distance along each end. Check the rest of the route before sharing.

The browser needs WebAssembly, WebGL 2 and WebCodecs with H.264. Rust in `film/` computes the camera and playback timeline and paints Arcade graphics. The browser bindings load visible map imagery, composite in WebGL and mux the MP4 using mp4-muxer 5.2.2 (MIT). Install the wasm32-unknown-unknown Rust target and run `bash film/build.sh` from web. The published effects bank is built separately with `python film/effects.py` and FFmpeg on a development machine.

TileRunner points are calculated by the Rust service. Distinct visits earn points on each run. Streaks of different Tileinhos earn combo bonuses, and new Tiles earn a larger bonus. Lifetime totals include discovery credit for imported coverage. Weekly totals sum dated activity awards from Monday UTC. Older first visits are estimates from available dated routes. Coverage snapshots cannot establish when a visit happened. Removing a route leaves the award intact. Regenerating a film never changes scores.

The public build includes an example points rule. The private deployment supplies its own read-only scoring expression via an untracked points.sql in the service directory. The activity API returns the resulting score and combo tier only.

## Data flow

* The Rust service handles accounts, pairing, coverage and sync in SQLite. Passwords use Argon2id. Browser sessions expire after 30 days and pairing codes after 10 minutes. Linked watch tokens have no expiry. Unlinking the watch or deleting the account revokes access. Sync pending runs before unlinking.
* The Garmin Connect phone bridge carries HTTPS requests. The watch requests a 96 by 96 zoom-17 grid around the first fix and submits distinct cells visited during the activity on save. Large cells use the zoom-17 origin of the containing zoom-14 tile. A 5 m margin applies independently at each level. Repeat submissions are idempotent.
* If pairing is unavailable, Tile Run prepares an offline grid at the first usable GPS fix. Without usable history every tile begins unvisited. RUN · EST. denotes provisional counts. Credited cells queue across launches and merge on the next connected launch. Server totals deduplicate by cell and level. Pinned maps have fixed extents.
* FIT, GPX and Squadrats KML files are processed in memory with the project's Python codecs. Uploads merge into coverage, with limits of 16 MiB per file and 500,000 cells per account. Track point hits are used without interpolating GPS gaps. See the optional Strava connection below.
* The browser displays OpenStreetMap with Leaflet. The optional Overpass worker builds shared regional vector pages and prioritizes nearby roads. The first request can take several minutes or fail in dense areas. The grid works without roads. Location history is sensitive and the service directory must remain private.

## Provider access

The folder picker supports Garmin ACTIVITY files and extracted Strava activity folders, including .fit.gz and .gpx.gz. The browser decompresses each file before upload. Garmin Connect Mobile transports watch requests. Cloud history via the Garmin Activity API requires onboarding and is not active.

Tile Run uses the watch GPS by default. The active 96 × 96 Tileinho and 12 × 12 Tile grid uses 1,170 bytes. The worldwide cache groups visited tiles by parent into 12-byte records (address with separate large flag plus eight mini masks). The transport wraps packed bytes in base64. The watch stages up to 128 pages of 336 records in a second bank and switches only after completion. Coverage is append-only, so a change in count invalidates a snapshot. Roads are regional. See [KML screenshots](https://pikos.org/tilerun/#kml).

### Strava

Register Tile Run with callback domain pikos.org and redirect URL https://pikos.org/tilerun/. Link from the signed-in dashboard using activity:read. A worker checks the most recent 100 visible activities every two hours and processes unseen GPS runs in batches of ten, with a 30 minute delay between full batches. Use KML or export files for older coverage. This is a beta polling schedule, not a webhook. Check capacity and API quotas before expanding. Disconnect deletes the encrypted refresh grant, Strava routes and processed IDs. Existing tile coverage stays until account deletion. To withdraw the grant at Strava, use My Apps there.

Supply a systemd LoadCredentialEncrypted entry named strava with JSON fields PIKOS_STRAVA_CLIENT_ID, PIKOS_STRAVA_CLIENT_SECRET and PIKOS_STRAVA_KEY (independent, stable 32 random bytes in base64). In-memory environment injection also works. Never put secrets in the repo, settings file or unit. Refresh grants are AES-GCM encrypted per account, using the account ID as associated data. Access tokens stay in memory. Imported GPS runs keep a simplified route in private history.

## Build and deploy

Use the installed Connect IQ SDK, device profiles and encrypted signing key from the desktop build.

```sh
~/.local/share/garminsync/tiles/py/bin/python web/build.py
cd web
cargo clippy --release -- -D warnings
cargo build --locked --release
```

Create a private ~/tilerun directory and a .venv there with fitdecode, requests, Pillow, numpy, contourpy 1.4, shapely 2 and defusedxml. The worker needs timeout and flock on Linux. The reverse proxy must preserve the /tilerun prefix. The public origin is fixed in the server and watch code.

Run deploy/publish.sh from web to publish to pikos. It verifies the host, installs the binaries and user systemd units, and preserves tiles.sqlite and settings. The route timer restores the prefix through Caddy's local admin API following a reload. If a permanent Caddyfile route is installed, disable the timer. Back up the database with the SQLite online backup API. Run cargo test --release and python test_terrain.py locally. Use python smoke.py and python test_planner.py with requests installed to check the live instance. These scripts create and delete temporary accounts.

## Optional donations

Create a hosted [Stripe payment link](https://docs.stripe.com/payment-links/create) for voluntary contributions. Set TILERUN_DONATE_URL in ~/tilerun/settings on the server to the public checkout URL and restart the tilerun user service. GitHub Sponsors, Ko-fi and PayPal donation links are also supported. An unset or unsupported URL hides the button. Payment details stay with the provider.

## Watch storage

Open the updated watch app with Garmin Connect connected, then refresh the sport page. Manage watches shows the latest report for each linked installation. Legacy links have no sport or storage details until updated.

The estimate subtracts encoded road and terrain payloads, a 128 KiB reserve (48 KiB on the standard fēnix 6 and 6S, 32 KiB on Forerunner 55) and 16 bytes per pending cell from the model simulator’s appStorageCapacity. It is an app budget. The Connect IQ storage API does not expose exact free disk space. Free RAM is sampled separately. A failed storage write or an incomplete map takes precedence over the estimate. A cached map indicates that pages were saved, with no guarantee of underlying geographic coverage.

## Tile Run simulator tests

On Forerunner 55 and standard fēnix 6 and 6S, Tile Run draws only the selected target and position arrow when roads are unavailable or RAM runs low. BACK switches between a red Tile and a yellow Tileinho. The distance follows that target, and both counts continue to update. A new map download can restore roads.

Forerunner 55 uses the `fr55` profile and buttons. Its 208 px display supports eight colours. The watch keeps a 96 × 96 Tileinho history grid, with roads for the central 32 × 32 Tileinhos. Connected runs refresh that area near the edge. The 16 road tiles take at most 96,000 encoded bytes, leaving room in the 128 KiB store for the grid and queued visits. Worldwide history stays on Pikos.

Forerunner 645 Music supports Tile Run, Skimo and Mountain Run with buttons and a 240 px display. Install the `fr645m` profile and matching FENIX5 simulator fonts. Run `python web/build.py fr645m` for production builds or `python web/simulator.py ski fr645m` for a simulator fixture.

For Tile Run on Forerunner 945 and the fēnix 6 family, install the fr945, fenix6, fenix6s, fenix6pro, fenix6spro and fenix6xpro profiles. These use Connect IQ 3.3 or later, buttons and a 16-colour map buffer. The standard 6 and 6S have a 128 KiB app heap and 256 KiB of app storage. Large histories and dense road networks can exceed that storage.

Use the Linux Connect IQ SDK, device profiles and matching simulator fonts installed for the build. The automated run also needs Xvfb and Pillow with XCB support. Close any existing Garmin simulator before a batch run. From the repository root, the following commands run all supported watches, a selection, or a single interactive session.

```sh
python="$HOME/.local/share/garminsync/tiles/py/bin/python"
"$python" web/run_rig.py
"$python" web/run_rig.py fr265s fr165 fr265 fr965 venu3 vivoactive5
TEST_EARLY_START=1 "$python" web/run_rig.py --out web/target/early-all
TEST_NO_ROADS=1 "$python" web/run_rig.py fr55 fenix6 fenix6s --out web/target/no-roads
"$python" web/run_rig.py --manual fr165
```

With no model arguments the rig checks the Tile Run download menu against the build profiles and tests every model. The early-start run exercises recording, pause and resume before the first GPS fix. Both runs check for red and yellow target colours in the map area.

Open `web/target/run-rig/index.html` after a batch. Switch between the seven screens to compare models and expand each log for checks and free memory in bytes. The report embeds all screenshots. Pass `--out DIRECTORY` to keep separate runs. If the simulator stalls before the first screen, the rig retries once in a fresh simulator and keeps the startup log. A failed check, missing screenshot, simulator crash or unresolved timeout returns a nonzero exit status.

Manual mode starts a visible simulator with a sample map. Wait for Ready. Press START or tap the upper half to record and move along the sample track. Switch between Tiles and Tileinhos with BACK or a lower tap. Use UP and DOWN or swipe to zoom. Pause with START or an upper tap, then save with BACK or a hold. The manual fixture leaves the activity queued.

The automated fixture runs on a private X display. It drives the actual watch delegates, recording session, map renderer and storage with synthetic GPS, roads, history and activity distance. It tests both target modes, the 5 m margin, duplicate visits, direction, zoom, pause, resume, save, queue persistence and a simulated upload acknowledgement. Forerunner profiles also check that touch is ignored. The test binaries use a separate application ID and disable network requests. Physical feedback, GPS accuracy and phone connectivity need hardware verification. On vívoactive 5 and 6, Tile Run vibrates without calling the unsupported tone API.

### Simulator captures

The three MP4s and setup screenshots in `assets/{skimo,mountainrun,tilerun}` show the Connect IQ simulator with sample positions, activity readings, coverage, pairing and sync responses. Watch rendering, terrain decoding, tile counting, button handling and activity recording run in Monkey C. The maps use OpenStreetMap vectors, NVE runout and slope data for Skimo, and Mapzen elevations for Mountain Run. The sample route and hazard markers are fictional. Footage is cropped to the simulator case and sped up 2.5×. No personal track or active pairing code is included.

Run `python web/simulator.py run`, `python web/simulator.py ski` or `python web/simulator.py mountain` in the build environment. The resulting FR165 PRG goes to `~/.local/share/garminsync/tiles/simulator-captures/fr165/` with a separate app ID. Launch it with the SDK’s monkeydo command and record the simulator window with pointer capture disabled. The driver starts at the pairing screen and exercises START, BACK, pause and save. Only the standard build writes sideload downloads.


### Elevation contours

The browser uses raw Mapzen Terrarium elevation samples and marching squares at local zooms. The map menu also offers the national Kartverket and GSI topographic maps, which already include contours. These choices affect only the web display. Kartverket plans to retire the current [topo service](https://cache.kartverket.no/) on 13 April 2027.

Skimo downloads vector contours independently of slope and NVE layers. Each road tile contains sequences of a positive 50 m level, point count and byte coordinate pairs. Zoomed-out views thin these to 100 or 200 m. Very dense tiles prioritize index lines and report partial coverage. Terrain derived from a global elevation model is approximate, with resolution varying by location.
