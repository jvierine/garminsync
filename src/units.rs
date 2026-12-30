use anyhow::{Context, Result, ensure};
use std::{fs, io::Write, path::Path};

#[derive(Default)]
pub struct Policy {
    pub allowed: Option<Vec<u32>>,
    pub excluded: Vec<u32>,
}

fn read(path: &Path) -> Result<Option<Vec<u32>>> {
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let ids = text
        .split_whitespace()
        .map(|s| s.parse().context("Invalid watch unit ID"))
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(ids))
}

fn unit(source: &Path) -> Result<u32> {
    let xml = fs::read_to_string(source.join(super::MARKER))?;
    let doc = roxmltree::Document::parse(&xml)?;
    let id = doc
        .root_element()
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "Id")
        .and_then(|n| n.text())
        .context("Missing watch unit ID")?
        .trim()
        .parse::<u32>()?;
    ensure!(id != 0 && id != u32::MAX, "Invalid watch unit ID");
    Ok(id)
}

impl Policy {
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(Self {
            allowed: read(&dir.join("allowed-units"))?,
            excluded: read(&dir.join("excluded-units"))?.unwrap_or_default(),
        })
    }

    pub fn unrestricted(&self) -> bool {
        self.allowed.is_none() && self.excluded.is_empty()
    }

    pub fn permits(&self, id: u32) -> bool {
        self.allowed.as_ref().is_none_or(|ids| ids.contains(&id)) && !self.excluded.contains(&id)
    }

    pub fn accepts(&self, source: &Path) -> Result<bool> {
        Ok(self.unrestricted() || self.permits(unit(source)?))
    }
}

pub fn allow_only(dir: &Path, source: &Path) -> Result<()> {
    let id = unit(source)?;
    ensure!(
        !Policy::load(dir)?.excluded.contains(&id),
        "Watch is explicitly excluded"
    );
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "{id}")?;
    file.as_file().sync_all()?;
    file.persist(dir.join("allowed-units"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_model_different_units() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let watch = |id| -> Result<_> {
            let path = dir.join(format!("watch-{id}"));
            fs::create_dir_all(path.join("GARMIN"))?;
            fs::write(
                path.join(super::super::MARKER),
                format!(
                    r#"<Device xmlns="urn:garmin"><Model><Description>Forerunner 165</Description></Model><Id>{id}</Id></Device>"#
                ),
            )?;
            Ok(path)
        };
        let a = watch(42)?;
        let b = watch(43)?;
        let default = Policy::load(dir)?;
        assert!(default.accepts(&a)? && default.accepts(&b)?);
        allow_only(dir, &a)?;
        let only = Policy::load(dir)?;
        assert!(only.accepts(&a)? && !only.accepts(&b)?);
        assert!(only.accepts(&watch(0)?).is_err());
        fs::write(b.join(super::super::MARKER), "<Device/>")?;
        assert!(only.accepts(&b).is_err());
        assert!(allow_only(dir, &b).is_err());
        assert_eq!(Policy::load(dir)?.allowed, Some(vec![42]));
        Ok(())
    }

    #[test]
    fn exclusions_win_and_empty_list_denies_all() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        fs::write(dir.join("excluded-units"), "42")?;
        let policy = Policy::load(dir)?;
        assert!(!policy.permits(42) && policy.permits(43));
        let path = dir.join("allowed-units");
        fs::write(&path, "42\n43")?;
        let policy = Policy::load(dir)?;
        assert!(!policy.permits(42) && policy.permits(43) && !policy.permits(44));
        fs::write(&path, "")?;
        assert!(!Policy::load(dir)?.permits(43));
        fs::write(&path, "invalid")?;
        assert!(Policy::load(dir).is_err());
        Ok(())
    }
}
