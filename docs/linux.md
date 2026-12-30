# Linux USB backup and Garmin Connect archives

[Back to garminsync](../README.md) · [Install](#install-on-arch-linux) · [Import an archive](#garmin-connect-account-archives)

## How backup works

After installation, connect the watch with a USB data cable and wait for the
backup completion notification. The watch can stay configured
for Garmin USB mode. No Garmin Connect account is involved.

Each connection updates `/data/garmin/YYYY-MM-DD/` using the computer's local
date. The GARMIN folder and any other exposed files retain their paths.
rsync checks contents and replaces changed files without deleting missing ones.
An interruption can leave a partial day. Reconnect to finish it.
Unchanged files can be hard-linked between days, so treat backups as read-only.
By default no files are written to the watch. The service runs while logged in.

## Sync only your watch

By default the service accepts every supported watch. If you also connect
development watches, stop the service before connecting them. With your own
watch mounted, use the directory containing its `GARMIN` folder as STORAGE.

```sh
systemctl --user stop garminsync
garminsync allow-only /path/to/storage
garminsync check-watch /path/to/storage
systemctl --user start garminsync
```

`allow-only` replaces the local allowlist with the watch's unique Garmin unit
ID. The service checks this ID before requesting USB transfer and checks the
mounted device again before backup and automatic map updates. Another watch of
the same model remains available for manual app installation.

To allow several watches, put one decimal unit ID per line in
`~/.local/share/garminsync/allowed-units`. An empty file blocks every watch.
Remove the file to restore the default. Explicit exclusions always win.
Restart the service after changes. Keep both ID files private.

## Exclude a specific watch

Put the decimal unit ID from the top-level `<Id>` in `GARMIN/GarminDevice.xml`
in `~/.local/share/garminsync/excluded-units`, one ID per line. Keep this file
private. Restart with `systemctl --user restart garminsync`. The exclusion
skips USB backup and the local Tile Run plugin for that unit. Other watches
keep their existing model support.

Run `garminsync check-watch /path/to/storage` on a mounted watch to check
the exclusion without syncing. Point it at the directory containing `GARMIN`.

## Install on Arch Linux

Install stable Rust with Cargo, pkgconf, glib2, libusb, gvfs, gvfs-mtp, rsync and libnotify.
Run from the repository root as the desktop user, with the watch unplugged.

```sh
sudo install -d -m 0700 -o "$(id -un)" -g "$(id -gn)" /data/garmin
sudo install -m 0644 70-garminsync.rules /etc/udev/rules.d/
sudo udevadm control --reload
./install.sh
```

The udev rules grant the active local user access to the two Garmin USB IDs.
The installer puts the Rust binary in `~/.local/bin`, enables the user service
and restarts it. Rerun `./install.sh` after updating the source.

## Manage backups

| Task | Command |
| --- | --- |
| Follow backup progress | `journalctl --user -u garminsync -f` |
| Check the service | `systemctl --user status garminsync.service` |
| Stop automatic backups | `systemctl --user disable --now garminsync.service` |
| Resume automatic backups | `systemctl --user enable --now garminsync.service` |

### USB compatibility

The service checks USB devices every three seconds. For Garmin 091e:0003 it
temporarily detaches the serial driver, checks lock status and protocol A1050,
then requests file transfer. It recognizes the target watch as 091e:5150,
mounts it through the desktop's GVfs MTP backend, and backs up all files
visible in its single internal storage volume. Other models may need different
IDs or protocols. Use with one watch at a time. Avoid running another Garmin
USB client at the same time.

The temporary mode request is informed by the
[Garmin USB protocol notes and implementation](https://github.com/lubaretsi/georgian-for-garmin/blob/main/crates/core/src/garmin_usb.rs).
This watch responds to product request 254 and advertises A1050.

## Garmin Connect account archives

Request the full export from [Garmin](https://www.garmin.com/en-US/account/datamanagement/exportdata).
When the email arrives, download each ZIP and import it separately.

```sh
garminsync import ~/Downloads/export.zip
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

To rebuild an index, replace `IMPORT_DIRECTORY` with the directory created by the import.

```sh
garminsync reindex /data/garmin/connect/IMPORT_DIRECTORY
```
