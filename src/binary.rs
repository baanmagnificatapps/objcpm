use crate::{archive, model::*, resolve::cache};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Seek},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub name: String,
    #[serde(deserialize_with = "crate::input::unique")]
    pub assets: BTreeMap<String, Asset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::input::unique")]
    pub platforms: Platforms,
}
#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    file: String,
    sha256: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_header: Option<String>,
}

fn simple(path: &str) -> bool {
    path.split('/').all(|p| {
        !p.is_empty()
            && !p.starts_with('.')
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    })
}

impl Recipe {
    pub fn validate(&self) -> Result<()> {
        ensure!(valid_name(&self.name), "invalid binary name");
        check_platforms(&self.platforms)?;
        for (key, a) in &self.assets {
            ensure!(
                matches!(key.as_str(), "apple" | "linux-aarch64" | "linux-x86_64"),
                "unknown platform {key}"
            );
            ensure!(
                simple(&a.file)
                    && !a.file.contains('/')
                    && simple(&a.path)
                    && valid_hex(&a.sha256, 64)
                    && a.prefix_header.as_deref().is_none_or(simple),
                "invalid asset metadata for {key}"
            );
            if key == "apple" {
                ensure!(
                    Path::new(&a.path).file_name().unwrap()
                        == format!("{}.xcframework", self.name).as_str(),
                    "expected matching xcframework name"
                );
            }
        }
        Ok(())
    }
    pub fn asset(&self) -> Result<&Asset> {
        let key = if cfg!(target_os = "macos") {
            "apple".to_string()
        } else {
            format!("linux-{}", std::env::consts::ARCH)
        };
        self.assets
            .get(&key)
            .with_context(|| format!("no {key} asset for {}", self.name))
    }

    pub fn install(
        &self,
        id: &str,
        tag: &str,
        stage: &Path,
        offline: bool,
        budget: &mut crate::resolve::Budget,
    ) -> Result<()> {
        let asset = self.asset()?;
        let url = format!("https://{id}/releases/download/{tag}/{}", asset.file);
        let file = verified_download(&url, &asset.sha256, offline, budget)?;
        let dir = stage.join("binary").join(&self.name);
        fs::create_dir_all(&dir)?;
        archive::extract(file, &dir, cfg!(target_os = "macos"), budget)?;
        let sdk = dir.join(&asset.path);
        if cfg!(target_os = "macos") {
            ensure!(
                Command::new("/usr/bin/codesign")
                    .args(["--verify", "--deep", "--strict"])
                    .arg(&sdk)
                    .status()?
                    .success(),
                "invalid XCFramework signature"
            );
            ensure!(
                sdk.join("Info.plist").is_file(),
                "missing xcframework metadata"
            );
        } else {
            ensure!(
                sdk.join("include").is_dir()
                    && sdk
                        .join(format!("lib/lib{}.so", self.name.to_lowercase()))
                        .is_file(),
                "expected a Linux SDK with include/ and lib/lib{}.so",
                self.name.to_lowercase()
            );
            if let Some(h) = &asset.prefix_header {
                ensure!(sdk.join("include").join(h).is_file(), "missing {h}");
            }
        }
        Ok(())
    }
}

fn verified_download(
    url: &str,
    sha: &str,
    offline: bool,
    budget: &mut crate::resolve::Budget,
) -> Result<File> {
    let dir = cache()?.join("assets");
    fs::create_dir_all(&dir)?;
    let path = dir.join(sha);
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    let cached = path.exists();
    let mut file = if cached {
        File::open(&path)?
    } else {
        ensure!(!offline, "asset not cached: {url}");
        let status = Command::new("curl")
            .args([
                "-q",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--max-redirs",
                "4",
                "--max-filesize",
                "268435456",
                "--max-time",
                "180",
                "--output",
            ])
            .arg(tmp.path())
            .arg(url)
            .status()?;
        ensure!(status.success(), "download failed: {url}");
        tmp.reopen()?
    };
    let size = file.metadata()?.len();
    ensure!(size <= 268435456, "archive exceeds 256 MiB");
    budget.charge(size)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == sha,
        "checksum mismatch for {url}"
    );
    if !cached {
        tmp.persist(path)?;
    }
    file.rewind()?;
    Ok(file)
}

pub fn mac_slice(dir: &Path) -> Result<PathBuf> {
    let output = Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(dir.join("Info.plist"))
        .output()?;
    let plist: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let libs = plist["AvailableLibraries"]
        .as_array()
        .context("invalid xcframework")?;
    let lib = libs
        .iter()
        .find(|l| l["SupportedPlatform"] == "macos")
        .context("missing macOS slice")?;
    let id = lib["LibraryIdentifier"]
        .as_str()
        .context("missing slice id")?;
    ensure!(simple(id) && !id.contains('/'), "unexpected slice id");
    Ok(PathBuf::from(id))
}

#[test]
fn asset_names_cannot_inject_paths_or_build_instructions() {
    for name in [
        "../file",
        "$ENV{HOME}",
        "a;b",
        "$(touch hi)",
        "a/../b",
        "/absolute",
    ] {
        assert!(!simple(name));
    }
    let agentgraph: Recipe =
        serde_json::from_str(include_str!("../examples/agentgraph.json")).unwrap();
    agentgraph.validate().unwrap();
}
