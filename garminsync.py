"""Back up the entire exposed storage of a USB Garmin watch once per connection."""
from datetime import date
from pathlib import Path
import logging
import os
import subprocess
import time

from gi.repository import Gio, GLib
from garmin_usb import switch

ROOT = Path("/data/garmin")


def watches(sysfs=Path("/sys/bus/usb/devices")):
    for vendor in sysfs.glob("*/idVendor"):
        device = vendor.parent
        try:
            if vendor.read_text().strip() != "091e":
                continue
            product = (device / "idProduct").read_text().strip()
            if product in ("0003", "5150"):
                yield (int((device / "busnum").read_text()),
                       int((device / "devnum").read_text()), product)
        except FileNotFoundError:
            continue  # Re-enumerating during a mode change.


def storage(bus, address):
    node = f"/dev/bus/usb/{bus:03}/{address:03}"
    monitor = Gio.VolumeMonitor.get()
    for volume in monitor.get_volumes():
        if volume.get_identifier("unix-device") != node:
            continue
        root = volume.get_activation_root()
        if not root or root.get_uri_scheme() != "mtp":
            continue
        if not root.get_path() or not Path(root.get_path()).is_dir():
            subprocess.run(["gio", "mount", "-d", node], timeout=45, check=True)
        path = root.get_path()
        if not path:
            break
        stores = list(Path(path).iterdir())
        if len(stores) != 1 or not stores[0].is_dir():
            raise RuntimeError("Expected one watch storage volume")
        return stores[0]
    raise RuntimeError("Waiting for Garmin MTP storage")


def backup(source, destination):
    marker = source / "GARMIN" / "GarminDevice.xml"
    if not marker.is_file():
        raise RuntimeError("Watch storage not ready")
    destination.mkdir(mode=0o700, exist_ok=True)
    previous = sorted(p for p in destination.parent.glob("????-??-??")
                      if p.name < destination.name and p.is_dir() and not p.is_symlink())
    args = ["rsync", "-rtc", "--stats", "--omit-dir-times"]
    if previous:
        args.append(f"--link-dest={previous[-1].absolute()}")
    subprocess.run([*args, "--", str(source) + "/", str(destination) + "/"],
                   check=True, timeout=3600)
    if not marker.is_file() or not (destination / "GARMIN/GarminDevice.xml").is_file():
        raise RuntimeError("Watch disconnected during backup")


def notify(message):
    logging.info(message)
    try:
        subprocess.run(["notify-send", "Garmin Sync", message], timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        pass


def run():
    os.umask(0o077)
    logging.basicConfig(level=logging.INFO, format="%(message)s")
    logging.info("Waiting for Garmin USB connections")
    done = set()
    retry = {}
    while True:
        context = GLib.MainContext.default()
        while context.pending():
            context.iteration(False)
        connected = set(watches())
        done.intersection_update(connected)
        retry = {k: v for k, v in retry.items() if k in connected}
        for key in connected - done:
            bus, address, product = key
            failures, after = retry.get(key, (0, 0))
            if time.monotonic() < after:
                continue
            try:
                if product == "0003":
                    logging.info("Requesting temporary file transfer mode")
                    switch(bus, address)
                    retry[key] = (failures, time.monotonic() + 30)
                    continue
                source = storage(bus, address)
                target = ROOT / date.today().isoformat()
                logging.info("Backing up to %s", target)
                backup(source, target)
                done.add(key)
                notify(f"Backup complete in {target}")
            except Exception as error:
                logging.warning("Backup pending: %s", error)
                if failures == 2:
                    notify("Backup pending. Retrying while connected. See the garminsync journal.")
                retry[key] = (failures + 1, time.monotonic() + min(60, 3 * 2**min(failures, 5)))
        time.sleep(3)


if __name__ == "__main__":
    run()
