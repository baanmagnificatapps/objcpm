use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

pub type Platforms = BTreeMap<String, String>;

pub fn version_pair(version: &str) -> Result<(u16, u16)> {
    let (major, minor) = version
        .split_once('.')
        .context("expected a minimum version like 15.4")?;
    let pair = (major.parse()?, minor.parse()?);
    ensure!(
        format!("{}.{}", pair.0, pair.1) == version,
        "invalid platform version"
    );
    Ok(pair)
}

pub fn check_platforms(platforms: &Platforms) -> Result<()> {
    for (os, min) in platforms {
        ensure!(
            matches!(os.as_str(), "ios" | "macos"),
            "unknown apple platform: {os}"
        );
        version_pair(min)?;
    }
    Ok(())
}

pub type Dependencies = BTreeMap<String, Selection>;

#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Selection {
    Tag {
        tag: String,
    },
    Binary {
        tag: String,
        binary: crate::binary::Recipe,
    },
    Branch {
        branch: String,
        commit: String,
    },
}

pub fn valid_id(id: &str) -> bool {
    let parts: Vec<_> = id.split('/').collect();
    parts.len() == 3
        && parts[0] == "github.com"
        && !id.ends_with(".git")
        && parts[1..].iter().all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphanumeric())
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_.".contains(&c))
        })
}

pub fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub fn valid_hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Selection {
    pub fn reference(&self) -> String {
        match self {
            Self::Tag { tag } | Self::Binary { tag, .. } => format!("refs/tags/{tag}"),
            Self::Branch { branch, .. } => format!("refs/heads/{branch}"),
        }
    }
    pub fn validate(&self) -> Result<()> {
        let name = match self {
            Self::Tag { tag } => tag,
            Self::Binary { tag, binary } => {
                binary.validate()?;
                tag
            }
            Self::Branch { branch, commit } => {
                ensure!(
                    valid_hex(commit, 40),
                    "use a full 40-character lowercase commit id"
                );
                branch
            }
        };
        ensure!(
            !name.starts_with('-')
                && name.split('/').all(|part| !part.is_empty()
                    && !part.starts_with('.')
                    && !part.ends_with('.')
                    && !part.ends_with(".lock")
                    && !part.contains("..")
                    && part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.+".contains(&c))),
            "expected a literal git tag or branch, got {name:?}"
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    App,
    Library,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u8,
    pub name: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platforms: Platforms,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<String>,
    #[serde(default)]
    pub dependencies: Dependencies,
}

impl Manifest {
    pub fn read(root: &Path) -> Result<Self> {
        let m: Self = serde_json::from_slice(
            &fs::read(root.join("objcpm.json"))
                .context("missing objcpm.json, run objcpm init first")?,
        )?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format == 1 && valid_name(&self.name),
            "expected format 1 and an alphanumeric package name starting with a letter"
        );
        ensure!(
            self.sources.len() + self.headers.len() <= 4096,
            "too many files"
        );
        ensure!(
            self.name != "Dependencies",
            "Dependencies is a reserved product name"
        );
        check_platforms(&self.platforms)?;
        for (id, selection) in &self.dependencies {
            ensure!(
                valid_id(id),
                "use a public lowercase github.com/owner/repo id: {id}"
            );
            selection.validate()?;
        }
        if self.kind == Kind::Library {
            ensure!(
                !self.sources.is_empty() && !self.headers.is_empty(),
                "{} needs sources and headers",
                self.name
            );
            ensure!(
                self.license.as_ref().is_some_and(|s| !s.trim().is_empty()),
                "missing license identifier"
            );
        }
        let mut paths = std::collections::HashSet::new();
        for path in self.sources.iter().chain(&self.headers) {
            ensure!(
                path.split('/').all(|p| !p.is_empty()
                    && !p.starts_with('.')
                    && p.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)))
                    && paths.insert(path.to_ascii_lowercase()),
                "unsafe or duplicate package path: {path}"
            );
        }
        ensure!(
            self.sources
                .iter()
                .all(|p| p.starts_with("Sources/") && (p.ends_with(".m") || p.ends_with(".c"))),
            "source files must be .m or .c under Sources/"
        );
        ensure!(
            self.headers
                .iter()
                .all(|p| p.starts_with(&format!("include/{}/", self.name)) && p.ends_with(".h")),
            "headers must be under include/{}/",
            self.name
        );
        ensure!(
            self.libraries.iter().all(|s| s == "sqlite3"),
            "only the sqlite3 system library is supported"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_moving_or_ambiguous_refs() {
        for selection in [
            r#"{"branch":"main"}"#,
            r#"{"commit":"abc"}"#,
            r#"{"tag":"v1","branch":"main"}"#,
            r#""^1.2""#,
        ] {
            assert!(serde_json::from_str::<Selection>(selection).is_err());
        }
        for tag in [
            "",
            "--all",
            "refs/../bad",
            "release*",
            "~1",
            "^1",
            "1:2",
            "v1..v2",
        ] {
            assert!(Selection::Tag { tag: tag.into() }.validate().is_err());
        }
    }
    #[test]
    fn repository_ids_are_not_urls_or_file_paths() {
        for id in [
            "github.com/org/..",
            "github.com/org/pkg.git",
            "github.com/user:p@org/pkg",
            "git@github.com:org/pkg",
            "file:///tmp/git",
            "github.com/org/pkg/x",
        ] {
            assert!(!valid_id(id));
        }
        assert!(valid_id("github.com/my-org/my_pkg"));
    }
}
