// Extract only regular files. Apple framework links are relative and created last.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Component, Path},
};

fn safe(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn write_file(dest: &Path, src: impl Read, executable: bool, left: &mut u64) -> Result<()> {
    fs::create_dir_all(dest.parent().unwrap())?;
    let mut file = File::create_new(dest)?;
    let bytes = io::copy(&mut src.take(*left + 1), &mut file)?;
    ensure!(bytes <= *left, "expanded archive exceeds the size limit");
    *left -= bytes;
    if executable {
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

pub fn extract(
    file: File,
    dir: &Path,
    apple: bool,
    budget: &mut crate::resolve::Budget,
) -> Result<()> {
    let limit = budget.0.min(512 * 1024 * 1024);
    let mut left = limit;
    if apple {
        let mut zip = zip::ZipArchive::new(file)?;
        ensure!(zip.len() <= 20000, "too many entries");
        let mut links = Vec::new();
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index)?;
            let path = entry.enclosed_name().context("invalid zip path")?;
            ensure!(safe(&path), "unsafe zip path");
            let dest = dir.join(path);
            if entry.is_symlink() {
                let mut link = String::new();
                entry.take(4097).read_to_string(&mut link)?;
                ensure!(
                    link.len() <= 4096 && safe(Path::new(&link)),
                    "unsafe framework symlink"
                );
                links.push((link, dest));
            } else if !entry.is_dir() {
                let executable = entry.unix_mode().unwrap_or(0) & 0o111 != 0;
                write_file(&dest, &mut entry, executable, &mut left)?;
            }
        }
        for (link, path) in links {
            ensure!(path.parent().unwrap().is_dir(), "missing link parent");
            symlink(link, path)?;
        }
    } else {
        let gzip = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(gzip.take(550 * 1024 * 1024));
        for (index, entry) in tar.entries()?.enumerate() {
            ensure!(index < 20000, "too many entries");
            let entry = entry?;
            let path = entry.path()?;
            ensure!(safe(&path), "unsafe tar path");
            if entry.header().entry_type().is_dir() {
                continue;
            }
            ensure!(
                entry.header().entry_type().is_file(),
                "expected a regular file"
            );
            write_file(&dir.join(path), entry, false, &mut left)?;
        }
    }
    budget.charge(limit - left)
}

#[test]
fn paths_stay_inside_package() {
    for path in ["../tmp", "/etc", "abc/../x", ""] {
        assert!(!safe(Path::new(path)));
    }
    assert!(safe(Path::new("Versions/Current/Headers")));
}
