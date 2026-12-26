# garminsync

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
No files are written to the watch. The service runs while logged in.

## Install on Arch Linux

Install python, python-gobject, libusb, uv, gvfs, gvfs-mtp, rsync and libnotify.
Run from this checkout as the desktop user, with the watch unplugged.

```sh
sudo install -d -m 0700 -o "$(id -un)" -g "$(id -gn)" /data/garmin
sudo install -m 0644 70-garminsync.rules /etc/udev/rules.d/
sudo udevadm control --reload
./install.sh
```

The udev rules grant the active local user access to the two Garmin USB IDs.
The installer creates a user virtual environment with PyUSB. Rerun it after
source changes. To inspect progress, run tests or stop automatic backups:

```sh
journalctl --user -u garminsync -f
~/.local/share/garminsync/venv/bin/python -m unittest -v
systemctl --user disable --now garminsync.service
```

The temporary mode request is informed by the
[Garmin USB protocol notes and implementation](https://github.com/lubaretsi/georgian-for-garmin/blob/main/crates/core/src/garmin_usb.rs).
This watch responds to product request 254 and advertises A1050.
