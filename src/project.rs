use crate::{model::Manifest, resolve::Lock};
use anyhow::{Result, ensure};
use std::{fs, path::Path};

// A journal makes a partially replaced project recoverable even if the process is killed.
const BACKUP: &str = ".objcpm-previous";
const OUTPUTS: [&str; 3] = ["objcpm.json", "objcpm.lock", ".objcpm"];

fn check_output(dir: &Path, name: &str) -> Result<()> {
    let path = dir.join(name);
    ensure!(
        !path.is_symlink(),
        "refusing a symlink at {}",
        path.display()
    );
    if path.exists() {
        let managed = if name == ".objcpm" {
            path.is_dir() && path.join("Packages.cmake").is_file()
        } else {
            path.is_file()
        };
        ensure!(managed, "refusing to replace {}", path.display());
    }
    Ok(())
}

pub fn recover() -> Result<()> {
    let backup = Path::new(BACKUP);
    ensure!(
        !backup.is_symlink(),
        "refusing a symlink as a project backup"
    );
    for name in OUTPUTS {
        check_output(Path::new("."), name)?;
        check_output(backup, name)?;
    }
    if !backup.join("pending").is_file() {
        return Ok(());
    }
    for name in OUTPUTS {
        if backup.join(name).exists() || backup.join(format!("{name}.absent")).exists() {
            if Path::new(name).exists() {
                let discarded = tempfile::tempdir_in(".")?;
                fs::rename(name, discarded.path().join("discard"))?;
            }
            if backup.join(name).exists() {
                fs::rename(backup.join(name), name)?;
            }
        }
    }
    let done = tempfile::tempdir_in(".")?;
    fs::rename(backup, done.path().join("recovered"))?;
    Ok(())
}

pub fn publish(stage: &Path, root: Option<&Manifest>, lock: Option<&Lock>) -> Result<()> {
    let temp = tempfile::tempdir_in(".")?;
    let mut files = vec![".objcpm"];
    if let Some(m) = root {
        fs::write(
            temp.path().join("objcpm.json"),
            serde_json::to_string_pretty(m)? + "\n",
        )?;
        files.push("objcpm.json");
    }
    if let Some(l) = lock {
        fs::write(
            temp.path().join("objcpm.lock"),
            serde_json::to_string_pretty(l)? + "\n",
        )?;
        files.push("objcpm.lock");
    }
    fs::rename(stage, temp.path().join(".objcpm"))?;
    let backup = Path::new(BACKUP);
    fs::create_dir(backup)?;
    fs::write(backup.join("pending"), "")?;
    let result = (|| -> Result<()> {
        for name in files {
            if Path::new(name).exists() {
                fs::rename(name, backup.join(name))?;
            } else {
                fs::write(backup.join(format!("{name}.absent")), "")?;
            }
            fs::rename(temp.path().join(name), name)?;
        }
        fs::rename(backup, temp.path().join("done"))?;
        Ok(())
    })();
    if result.is_err() {
        recover()?;
    }
    result
}
