mod connect;
mod tiles;
mod units;
mod usb;
use anyhow::{Context, Result, bail, ensure};
use gio::{glib, prelude::*};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const ROOT: &str = "/data/garmin";
const MARKER: &str = "GARMIN/GarminDevice.xml";

fn storage(bus: u8, address: u8) -> Result<PathBuf> {
    let node = format!("/dev/bus/usb/{bus:03}/{address:03}");
    let volume = gio::VolumeMonitor::get()
        .volumes()
        .into_iter()
        .find(|v| v.identifier("unix-device").as_deref() == Some(node.as_str()))
        .context("Waiting for Garmin volume")?;
    let root = volume
        .activation_root()
        .context("Missing activation root")?;
    ensure!(root.has_uri_scheme("mtp"), "Expected MTP volume");
    if !root.path().is_some_and(|p| p.is_dir()) {
        ensure!(
            Command::new("timeout")
                .args(["45", "gio", "mount", "-d", &node])
                .status()?
                .success(),
            "MTP mount failed"
        );
    }
    let mut stores = fs::read_dir(root.path().context("Waiting for GVfs")?)?;
    let source = stores.next().context("No storage")??.path();
    ensure!(stores.next().is_none(), "Expected one storage volume");
    Ok(source)
}

fn backup(source: &Path, dest: &Path) -> Result<()> {
    ensure!(source.join(MARKER).is_file(), "Watch not ready");
    fs::create_dir_all(dest)?;
    let previous = fs::read_dir(dest.parent().context("Missing backup root")?)?
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir())
                && e.file_name().len() == 10
                && e.path().as_path() < dest
        })
        .map(|e| e.path())
        .filter(|p| p.join(MARKER).is_file())
        .max();
    let mut cmd = Command::new("timeout");
    cmd.args(["3600", "rsync", "-rtc", "--stats", "--omit-dir-times"]);
    if let Some(prev) = previous {
        cmd.arg(format!("--link-dest={}", prev.display()));
    }
    ensure!(
        cmd.arg("--")
            .arg(source.join(""))
            .arg(dest)
            .status()?
            .success(),
        "rsync failed"
    );
    ensure!(
        source.join(MARKER).is_file() && dest.join(MARKER).is_file(),
        "Disconnected"
    );
    Ok(())
}

fn notify(s: &str) {
    println!("{s}");
    let _ = Command::new("timeout")
        .args(["5", "notify-send", "Garmin Sync", s])
        .status();
}

fn watch(policy: units::Policy) -> Result<()> {
    let mut states = std::collections::HashMap::new();
    let _monitor = gio::VolumeMonitor::get();
    let ctx = glib::MainContext::default();
    println!("Waiting for Garmin USB connections");
    loop {
        while ctx.pending() {
            ctx.iteration(false);
        }
        let devices: Vec<_> =
            rusb::devices()?
                .iter()
                .filter_map(|d| {
                    let desc = d.device_descriptor().ok()?;
                    (desc.vendor_id() == 0x091e && matches!(desc.product_id(), 3 | 0x5150))
                        .then_some((d.bus_number(), d.address(), desc.product_id()))
                })
                .collect();
        states.retain(|key, _| devices.contains(key));
        for (bus, addr, pid) in devices {
            let (done, next, failures) =
                states
                    .entry((bus, addr, pid))
                    .or_insert((false, Instant::now(), 0u32));
            if *done || Instant::now() < *next {
                continue;
            }
            let result = (|| -> Result<()> {
                if pid == 3 {
                    println!("Requesting temporary file transfer mode");
                    if !usb::switch(bus, addr, &policy)? {
                        *done = true;
                        println!("Skipping excluded watch");
                        return Ok(());
                    }
                    *next = Instant::now() + Duration::from_secs(30);
                } else {
                    let source = storage(bus, addr)?;
                    if !policy.accepts(&source)? {
                        *done = true;
                        println!("Skipping excluded watch");
                        return Ok(());
                    }
                    let today = glib::DateTime::now_local()?.format("%F")?;
                    let target = Path::new(ROOT).join(today.as_str());
                    println!("Checking {}", target.display());
                    backup(&source, &target)?;
                    *done = true;
                    match tiles::after_backup(&source) {
                        Ok(true) => {
                            notify("Backup and Tile Run map sync complete. Safe to disconnect.")
                        }
                        Ok(false) => notify(&format!("Backup complete in {}", target.display())),
                        Err(error) => {
                            eprintln!("Tile Run sync: {error:#}");
                            notify(
                                "Backup complete. Tile Run update failed. See garminsync journal.",
                            );
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                eprintln!("Backup pending: {e:#}");
                *failures += 1;
                if *failures == 3 {
                    notify("Backup pending. Retrying while connected. See garminsync journal.");
                }
                *next =
                    Instant::now() + Duration::from_secs((3u64 << (*failures - 1).min(5)).min(60));
            }
        }
        thread::sleep(Duration::from_secs(3));
    }
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let root = Path::new(ROOT).join("connect");
    let dir = glib::home_dir().join(".local/share/garminsync");
    match args.first().map(String::as_str) {
        Some("watch") => watch(units::Policy::load(&dir)?),
        Some("allow-only") if args.len() == 2 => {
            units::allow_only(&dir, Path::new(&args[1]))?;
            println!("Only this watch is allowed. Restart garminsync.service to apply.");
            Ok(())
        }
        Some("check-watch") if args.len() == 2 => {
            println!(
                "{}",
                if !units::Policy::load(&dir)?.accepts(Path::new(&args[1]))? {
                    "Excluded"
                } else {
                    "Allowed"
                }
            );
            Ok(())
        }
        Some("tiles") => tiles::cli(&args[1..]),
        Some("import") if args.len() == 2 => connect::import(Path::new(&args[1]), &root),
        Some("reindex") if args.len() == 2 => connect::reindex(Path::new(&args[1])),
        Some("list") => connect::list(&root, &args[1..]),
        _ => bail!(
            "Usage: garminsync watch | allow-only STORAGE | check-watch STORAGE | tiles enable|disable|build|status|history | import EXPORT.zip | reindex IMPORT_DIR | list [category] [YYYY-MM-DD] [YYYY-MM-DD]"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let src = dir.join("watch");
        let a = dir.join("2026-01-01");
        let b = dir.join("2026-01-02");
        assert!(backup(&src, &a).is_err());
        fs::create_dir_all(src.join("GARMIN"))?;
        fs::write(src.join(MARKER), "ok")?;
        fs::write(src.join("activity.fit"), "abc")?;
        backup(&src, &a)?;
        backup(&src, &b)?;
        fs::write(src.join("activity.fit"), "xyz")?;
        backup(&src, &b)?;
        fs::remove_file(src.join("activity.fit"))?;
        backup(&src, &b)?;
        assert_eq!(fs::read(a.join("activity.fit"))?, b"abc");
        assert_eq!(fs::read(b.join("activity.fit"))?, b"xyz");
        Ok(())
    }
}
