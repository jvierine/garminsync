# Tile Run Sync

[Install Tile Run Sync](https://pikos.org/tilerun/) for an account-backed running app. It uses its own Connect IQ ID and TRSYNC.PRG. The original personal USB build stays separate.

Choose the exact model, copy the PRG to GARMIN/APPS, eject and launch it. Create a Tile Run account, enter the one-time watch code and get a GPS fix with Garmin Connect Mobile connected. Wait for Map ready for roads where available. Save a run and wait for Synced before exiting. If the upload fails, reopen with a connection to retry.

## Sign-in

Create a custom username and password or continue with Google. If you already have a username, sign in with it first and select **Link Google** on your dashboard. Signing in directly with a new Google identity creates a separate account. Each Google identity can belong to only one Tile Run account. Linked accounts keep their original password login.

The service uses the public Google web client ID in TILERUN_GOOGLE_CLIENT_ID. Authorize https://pikos.org as a JavaScript origin. The Google Identity Services popup returns a signed ID token. Each ten-minute browser challenge is consumed once and bound to the existing session when linking. The server verifies the signature, issuer, audience, expiry and nonce before storing a hash of Google's stable subject identifier. It does not persist ID tokens, email addresses or Google profile information. Account deletion removes the association.

## Data flow

* The Rust service handles accounts, pairing, coverage and sync in SQLite. Passwords use Argon2id. Browser sessions expire after 30 days and pairing codes after 10 minutes. Linked watch tokens have no expiry. Unlinking the watch or deleting the account revokes access. Sync pending runs before unlinking.
* The Garmin Connect phone bridge carries HTTPS requests. The watch requests a 96 by 96 zoom-17 grid around the first fix and submits newly credited cells on save. Large cells use the zoom-17 origin of the containing zoom-14 tile. A 5 m margin applies independently at each level. Repeat submissions are idempotent.
* The grid stays fixed for the session. No credit is earned outside the region. Offline use needs a previously synced region and no pending upload. A run with new cells invalidates the old grid until it syncs again. The watch saves the activity to Garmin separately.
* FIT, GPX and Squadrats KML files are processed in memory with the project's Python codecs. Uploads merge into coverage, with limits of 16 MiB per file and 500,000 cells per account. Track point hits are used without interpolating GPS gaps. There is no automatic cloud history pull.
* The browser displays OpenStreetMap with Leaflet. The optional Overpass worker builds shared regional vector pages and prioritizes nearby roads. The first request can take several minutes or fail in dense areas. The grid works without roads. Location history is sensitive and the service directory must remain private.

## Build and deploy

Use the installed Connect IQ SDK, device profiles and encrypted signing key from the desktop build.

```sh
~/.local/share/garminsync/tiles/py/bin/python web/build.py
cd web
cargo clippy --release -- -D warnings
cargo build --locked --release
```

Create a private ~/tilerun directory and a .venv there with fitdecode, requests, Pillow, shapely 2 and defusedxml. The worker needs timeout and flock on Linux. The reverse proxy must preserve the /tilerun prefix. The public origin is fixed in the server and watch code.

Run deploy/publish.sh from web to publish to pikos. It verifies the host, installs the binaries and user systemd units, and preserves tiles.sqlite and settings. The route timer restores the prefix through Caddy's local admin API following a reload. If a permanent Caddyfile route is installed, disable the timer. Back up the database with the SQLite online backup API. Run python smoke.py with requests installed to verify published builds using two disposable test accounts.

## Optional donations

Create a hosted [Stripe payment link](https://docs.stripe.com/payment-links/create) for voluntary contributions. Set TILERUN_DONATE_URL in ~/tilerun/settings on the server to the public checkout URL and restart the tilerun user service. GitHub Sponsors, Ko-fi and PayPal donation links are also supported. An unset or unsupported URL hides the button. Payment details stay with the provider.
