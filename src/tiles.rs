//! Opt-in, post-backup hook. Never retry a successful backup because a map failed.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn state() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("HOME").context("HOME missing")?)
            .join(".local/share/garminsync/tiles"),
    )
}

fn check_watch(root: &Path) -> Result<()> {
    let xml = fs::read_to_string(root.join(super::MARKER))?;
    let model = xml.split("</Model>").next().unwrap_or_default();
    ensure!(
        model.contains("<PartNumber>006-B4432-00</PartNumber>")
            && model.contains("<Description>Forerunner 165</Description>"),
        "Tile Run requires a Forerunner 165"
    );
    ensure!(root.join("GARMIN/Apps").is_dir(), "Apps folder missing");
    Ok(())
}

fn build(dir: &Path) -> Result<PathBuf> {
    ensure!(
        Command::new("timeout")
            .arg("1200")
            .arg(dir.join("py/bin/python"))
            .arg(dir.join("plugin/build.py"))
            .status()?
            .success(),
        "Tile Run build failed"
    );
    Ok(dir.join("TILERUN.PRG"))
}

fn transfer(dir: &Path, root: &Path, prg: &Path) -> Result<()> {
    check_watch(root)?;
    let app = root.join("GARMIN/Apps/TILERUN.PRG");
    let bytes = fs::read(prg)?;
    ensure!(
        (1024..=10 * 1024 * 1024).contains(&bytes.len()),
        "Invalid application size"
    );
    let prior = dir.join("last-installed.prg");
    if app.try_exists()? {
        let current = fs::read(&app)?;
        if current == bytes {
            return Ok(());
        }
        ensure!(
            fs::read(&prior).is_ok_and(|old| old == current),
            "Unrecognized TILERUN.PRG on watch, leaving it untouched"
        );
    }
    // gio uses the MTP backend directly, including its close/commit operation.
    ensure!(
        Command::new("gio")
            .args(["copy", "-T"])
            .arg(prg)
            .arg(&app)
            .status()?
            .success(),
        "MTP copy failed"
    );
    ensure!(fs::read(&app)? == bytes, "Watch read-back mismatch");
    fs::write(dir.join("verified.tmp"), bytes)?;
    fs::rename(dir.join("verified.tmp"), prior)?;
    Ok(())
}

pub fn after_backup(root: &Path) -> Result<bool> {
    let dir = state()?;
    if !dir.join("enabled").is_file() {
        return Ok(false);
    }
    check_watch(root)?;
    super::notify("Backup complete. Preparing Tile Run maps. Keep the watch connected.");
    let prg = build(&dir)?;
    transfer(&dir, root, &prg)?;
    Ok(true)
}

pub fn cli(args: &[String]) -> Result<()> {
    let dir = state()?;
    match args.first().map(String::as_str) {
        Some("history") => {
            ensure!(
                Command::new(dir.join("py/bin/python"))
                    .arg(dir.join("plugin/build.py"))
                    .args(args)
                    .status()?
                    .success(),
                "History configuration failed"
            );
        }
        Some("enable") => {
            build(&dir)?;
            fs::write(dir.join("enabled"), b"fr165\n")?;
        }
        Some("disable") => {
            if dir.join("enabled").try_exists()? {
                fs::remove_file(dir.join("enabled"))?;
            }
        }
        Some("build") => {
            build(&dir)?;
        }
        Some("status") => println!(
            "Tile Run {}",
            if dir.join("enabled").is_file() {
                "enabled"
            } else {
                "disabled"
            }
        ),
        _ => anyhow::bail!("Usage: garminsync tiles enable|disable|build|status|history"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_is_scoped_and_verified() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        fs::create_dir_all(root.join("GARMIN/Apps"))?;
        fs::write(
            root.join(super::super::MARKER),
            "<Model><Description>Other</Description></Model>",
        )?;
        let prg = root.join("test.prg");
        fs::write(&prg, vec![1; 2048])?;
        assert!(transfer(root, root, &prg).is_err());
        fs::write(
            root.join(super::super::MARKER),
            "<Model><PartNumber>006-B4432-00</PartNumber><Description>Forerunner 165</Description></Model>",
        )?;
        transfer(root, root, &prg)?;
        fs::write(&prg, vec![2; 2048])?;
        transfer(root, root, &prg)?;
        let app = root.join("GARMIN/Apps/TILERUN.PRG");
        assert_eq!(fs::read(&app)?, vec![2; 2048]);
        fs::write(&app, b"other")?;
        assert!(transfer(root, root, &prg).is_err());
        assert_eq!(fs::read(app)?, b"other");
        Ok(())
    }
}
