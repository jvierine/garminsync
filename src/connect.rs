//! Import Garmin's account ZIP without sending credentials or data over the network.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Component, Path},
};
use zip::ZipArchive;
pub fn reindex(dir: &Path) -> Result<()> {
    let mut output = tempfile::NamedTempFile::new_in(dir)?;
    for line in BufReader::new(File::open(dir.join("files.jsonl"))?).lines() {
        let item: Value = serde_json::from_str(&line?)?;
        let name = item["path"].as_str().context("Missing path")?;
        if !name.to_ascii_lowercase().ends_with(".json") {
            continue;
        }
        ensure!(
            Path::new(name)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
            "Unsafe path"
        );
        let file = File::open(dir.join(name))?;
        if file.metadata()?.len() <= MAX_JSON {
            let value: Value =
                serde_json::from_reader(BufReader::new(file)).context("Invalid export JSON")?;
            index(&value, category(name), name, output.as_file_mut())?;
        }
    }
    output.persist(dir.join("records.jsonl"))?;
    Ok(())
}
const MAX_JSON: u64 = 512 * 1024 * 1024;

fn category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    for (needle, kind) in [
        ("sleep", "sleep"),
        ("hrv", "hrv"),
        ("stress", "stress"),
        ("bodybattery", "body-battery"),
        ("heartrate", "heart-rate"),
        ("steps", "steps"),
        ("udsfile", "daily"),
        ("daily", "daily"),
        ("activity", "activities"),
        ("activities", "activities"),
        ("wellness", "wellness"),
    ] {
        if lower.contains(needle) {
            return kind;
        }
    }
    "other"
}
fn day(value: &Value) -> Option<String> {
    for key in [
        "calendarDate",
        "sleepDate",
        "summaryDate",
        "date",
        "startTimeLocal",
        "startTimeGMT",
        "beginTimestamp",
        "startTimestampGMT",
        "startTimestampLocal",
    ] {
        if let Some(v) = value.get(key) {
            if let Some(s) = v.as_str().and_then(|s| s.get(..10))
                && valid_date(s)
            {
                return Some(s.to_owned());
            }
            if let Some(n) = v.as_i64().or_else(|| v.as_f64().map(|x| x as i64)) {
                let secs = if n > 100_000_000_000 { n / 1000 } else { n };
                if let Ok(t) = gio::glib::DateTime::from_unix_utc(secs) {
                    return Some(t.format("%F").ok()?.to_string());
                }
            }
        }
    }
    None
}
fn valid_date(s: &str) -> bool {
    s.len() == 10
        && s.bytes().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}
fn index(value: &Value, kind: &str, path: &str, out: &mut File) -> Result<()> {
    if let Some(date) = day(value) {
        writeln!(
            out,
            "{}",
            json!({"date":date,"category":kind,"source":path,"data":value})
        )?;
    } else if let Some(rows) = value.as_array() {
        for row in rows {
            index(row, kind, path, out)?;
        }
    } else if let Some(obj) = value.as_object() {
        for (key, child) in obj {
            let sub = category(key);
            index(child, if sub == "other" { kind } else { sub }, path, out)?;
        }
    }
    Ok(())
}

struct Import {
    remaining: u64,
    count: usize,
    fit: usize,
    records: File,
    files: File,
}
impl Import {
    fn extract(&mut self, archive: &Path, stage: &Path, folder: &Path, depth: usize) -> Result<()> {
        let mut zip = ZipArchive::new(BufReader::new(File::open(archive)?))?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let rel = entry.enclosed_name().context("Unsafe ZIP path")?;
            ensure!(
                !entry.is_symlink() && rel.components().all(|x| matches!(x, Component::Normal(_))),
                "Unsafe entry"
            );
            let dest = folder.join(&rel);
            if entry.is_dir() {
                fs::create_dir_all(dest)?;
                continue;
            }
            ensure!(
                self.count < 1_000_000 && entry.size() <= self.remaining,
                "Archive limit exceeded"
            );
            fs::create_dir_all(dest.parent().context("No parent")?)?;
            let size = entry.size();
            let mut output = File::create_new(&dest)?;
            let copied = io::copy(&mut entry.by_ref().take(size + 1), &mut output)?;
            ensure!(copied == size, "Invalid entry length");
            drop(output);
            self.remaining -= size;
            self.count += 1;
            let name = dest.strip_prefix(stage)?.to_string_lossy();
            let lower = name.to_ascii_lowercase();
            let fit = lower.ends_with(".fit");
            self.fit += usize::from(fit);
            let kind = if fit && lower.contains("uploaded-files") {
                "activities"
            } else {
                category(&lower)
            };
            writeln!(
                self.files,
                "{}",
                json!({"category":kind,"path":name,"bytes":size})
            )?;
            if lower.ends_with(".json") && size <= MAX_JSON {
                if let Ok(v) =
                    serde_json::from_reader::<_, Value>(BufReader::new(File::open(&dest)?))
                {
                    index(&v, kind, &name, &mut self.records)?;
                }
            } else if lower.ends_with(".zip") && depth < 3 && lower.contains("di_connect") {
                let sub = stage.join("unpacked").join(self.count.to_string());
                self.extract(&dest, stage, &sub, depth + 1)?;
            }
        }
        Ok(())
    }
}
pub fn import(input: &Path, root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    let stage = tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(root)?;
    let path = stage.path();
    let mut job = Import {
        remaining: 100 * 1024 * 1024 * 1024,
        count: 0,
        fit: 0,
        records: File::create_new(path.join("records.jsonl"))?,
        files: File::create_new(path.join("files.jsonl"))?,
    };
    job.extract(input, path, &path.join("original"), 0)?;
    ensure!(job.count > 0, "Empty archive");
    let stamp = gio::glib::DateTime::now_local()?.format("%Y-%m-%d_%H%M%S_%f")?;
    let target = root.join(stamp.as_str());
    fs::rename(path, &target)?;
    println!(
        "Imported {} files including {} FIT files in {}",
        job.count,
        job.fit,
        target.display()
    );
    Ok(())
}

pub fn list(root: &Path, args: &[String]) -> Result<()> {
    ensure!(
        args.len() <= 3 && args.iter().skip(1).all(|s| valid_date(s)),
        "Expected category and ISO dates"
    );
    let mut dirs = fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    dirs.sort_by_key(|e| e.file_name());
    for dir in dirs {
        if !dir.file_type()?.is_dir() || dir.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let file = dir.path().join("records.jsonl");
        if !file.is_file() {
            continue;
        }
        for line in BufReader::new(File::open(file)?).lines() {
            let line = line?;
            let row: Value = serde_json::from_str(&line)?;
            let date = row["date"].as_str().context("Missing date")?;
            if args
                .first()
                .is_some_and(|c| c != "all" && row["category"] != *c)
                || args.get(1).is_some_and(|d| date < d.as_str())
                || args.get(2).is_some_and(|d| date > d.as_str())
            {
                continue;
            }
            println!("{line}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(name: &str, data: &[u8]) -> Result<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(data)?;
        Ok(zip.finish()?.into_inner())
    }
    #[test]
    fn nested_activity_and_dates() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("export.zip");
        let root = dir.path().join("connect");
        let zip = archive("activity.fit", b"test")?;
        fs::write(
            &src,
            archive(
                "DI_CONNECT/DI-Connect-Fitness-Uploaded-Files/part.zip",
                &zip,
            )?,
        )?;
        import(&src, &root)?;
        let path = fs::read_dir(&root)?.next().unwrap()?.path();
        assert_eq!(fs::read(path.join("unpacked/1/activity.fit"))?, b"test");
        assert_eq!(
            day(&json!({"calendarDate":"2025-01-02"})).unwrap(),
            "2025-01-02"
        );
        assert_eq!(category("2025_sleepData.json"), "sleep");
        Ok(())
    }
    #[test]
    fn sleep_records() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("export.zip");
        let root = dir.path().join("connect");
        fs::write(
            &src,
            archive(
                "DI_CONNECT/sleepData.json",
                br#"[{"calendarDate":"2025-01-02","minutes":30}]"#,
            )?,
        )?;
        import(&src, &root)?;
        let path = fs::read_dir(&root)?.next().unwrap()?.path();
        let row: Value = serde_json::from_reader(File::open(path.join("records.jsonl"))?)?;
        assert_eq!(row["category"], "sleep");
        assert_eq!(row["date"], "2025-01-02");
        assert_eq!(row["data"]["minutes"], 30);
        Ok(())
    }
    #[test]
    fn no_traversal() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("export.zip");
        let root = dir.path().join("connect");
        fs::write(&src, archive("../escape", b"test")?)?;
        assert!(import(&src, &root).is_err());
        assert_eq!(fs::read_dir(root)?.count(), 0);
        Ok(())
    }
}
