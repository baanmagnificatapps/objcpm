use crate::{git::Repo, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub format: u8,
    pub manifest_sha256: String,
    #[serde(deserialize_with = "crate::input::unique")]
    pub roots: Dependencies,
    #[serde(deserialize_with = "crate::input::unique")]
    pub packages: BTreeMap<String, Pin>,
}

#[derive(Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub name: String,
    pub commit: String,
    pub source_sha256: String,
    #[serde(deserialize_with = "crate::input::unique")]
    pub dependencies: Dependencies,
}

impl Lock {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format == 1 && valid_hex(&self.manifest_sha256, 64) && self.packages.len() <= 512,
            "invalid lockfile"
        );
        for (id, pin) in &self.packages {
            ensure!(
                valid_id(id)
                    && valid_name(&pin.name)
                    && valid_hex(&pin.commit, 40)
                    && valid_hex(&pin.source_sha256, 64),
                "invalid package in lockfile"
            );
        }
        for (id, selection) in self
            .roots
            .iter()
            .chain(self.packages.values().flat_map(|pin| &pin.dependencies))
        {
            selection.validate()?;
            let pin = self
                .packages
                .get(id)
                .context("missing dependency in lockfile")?;
            if let Selection::Branch { commit, .. } = selection {
                ensure!(*commit == pin.commit, "branch pin mismatch");
            }
        }
        Ok(())
    }
}

pub fn digest(m: &Manifest) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(m)?)))
}

pub fn cache() -> Result<PathBuf> {
    let path = std::env::var_os("OBJCPM_CACHE")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".cache/objcpm")))
        .context("set OBJCPM_CACHE to a writable directory")?;
    fs::create_dir_all(&path)?;
    Ok(path)
}

// Count fetched git objects, verified archives and expanded package data together.
pub struct Budget(pub u64);

impl Budget {
    pub fn charge(&mut self, bytes: u64) -> Result<()> {
        self.0 = self
            .0
            .checked_sub(bytes)
            .context("install exceeds the total size limit")?;
        Ok(())
    }
}

fn copy_package(budget: &mut Budget, from: &Path, to: &Path, m: &Manifest) -> Result<String> {
    let mut hash = Sha256::new();
    let mut files = vec!["objcpm.json", "LICENSE"];
    files.extend(m.headers.iter().chain(&m.sources).map(String::as_str));
    files.sort();
    let mut total = 0;
    for path in files {
        let src = from.join(path);
        ensure!(
            src.is_file()
                && !src.is_symlink()
                && src.canonicalize()?.starts_with(from.canonicalize()?),
            "invalid package file: {path}"
        );
        total += src.metadata()?.len();
        ensure!(total <= 128 * 1024 * 1024, "package exceeds 128 MiB");
        budget.charge(src.metadata()?.len())?;
        let data = fs::read(src)?;
        for part in [path.as_bytes(), &data] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        let dest = to.join(path);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(dest, data)?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

// Resolve one exact revision per repository. The active stack is only for cycle detection.
pub struct Resolver<'a> {
    pub old: &'a Lock,
    pub offline: bool,
    pub stage: &'a Path,
    pub lock: Lock,
    pub ordered: Vec<Manifest>,
    pub binaries: Vec<crate::binary::Recipe>,
    budget: Budget,
    deadline: std::time::Instant,
    active: Vec<String>,
    seen: BTreeSet<(String, Selection)>,
    paths: BTreeMap<String, String>,
}

impl<'a> Resolver<'a> {
    pub fn resolve(root: &Manifest, old: &'a Lock, offline: bool, stage: &'a Path) -> Result<Self> {
        let mut r = Self {
            old,
            offline,
            stage,
            lock: Lock {
                format: 1,
                roots: root.dependencies.clone(),
                manifest_sha256: digest(root)?,
                ..Lock::default()
            },
            ordered: vec![],
            binaries: vec![],
            budget: Budget(1024 * 1024 * 1024),
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(900),
            active: vec![],
            seen: BTreeSet::new(),
            paths: BTreeMap::new(),
        };
        for (id, req) in &root.dependencies {
            r.visit(id, req)?;
        }
        Ok(r)
    }

    fn visit(&mut self, id: &str, req: &Selection) -> Result<()> {
        ensure!(
            std::time::Instant::now() < self.deadline,
            "install timed out"
        );
        let route = format!(
            "app -> {}{id}",
            self.active
                .iter()
                .map(|p| format!("{p} -> "))
                .collect::<String>()
        );
        ensure!(
            !self.active.iter().any(|i| i == id),
            "dependency cycle: {route}"
        );
        ensure!(
            self.active.len() < 64 && self.seen.len() < 512,
            "dependency graph too large"
        );
        if !self.seen.insert((id.to_owned(), req.clone())) {
            return Ok(());
        }
        let parent = self.active.last();
        let previous = self.old.packages.get(id).filter(|_| {
            let previous_request = match parent {
                Some(p) => self
                    .old
                    .packages
                    .get(p)
                    .and_then(|pin| pin.dependencies.get(id)),
                None => self.old.roots.get(id),
            };
            previous_request == Some(req)
        });
        if let Selection::Binary { tag, binary } = req {
            ensure!(
                !self.lock.packages.contains_key(id)
                    && !self
                        .lock
                        .packages
                        .values()
                        .any(|p| p.name.eq_ignore_ascii_case(&binary.name)),
                "conflicting binary dependency {id}"
            );
            let commit = if let Some(p) = previous {
                ensure!(valid_hex(&p.commit, 40), "invalid binary commit");
                p.commit.clone()
            } else {
                ensure!(!self.offline, "missing locked tag for {id}");
                Repo::fetch(id, req, None, &mut self.budget)?.1
            };
            let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(binary)?));
            let pin = Pin {
                name: binary.name.clone(),
                commit,
                source_sha256: hash,
                dependencies: Dependencies::new(),
            };
            ensure!(
                previous.is_none_or(|p| p == &pin),
                "binary recipe differs from lock"
            );
            binary.install(id, tag, self.stage, self.offline, &mut self.budget)?;
            self.lock.packages.insert(id.into(), pin);
            self.paths.insert(id.into(), route);
            self.binaries.push(binary.clone());
            return Ok(());
        }
        let (manifest, pin) = self
            .source(id, req, previous)
            .with_context(|| format!("resolving {route}"))?;
        if let Some(existing) = self.lock.packages.get(id) {
            ensure!(
                existing == &pin,
                "conflicting revisions: {} ({}) and {route} ({})",
                self.paths[id],
                existing.commit,
                pin.commit
            );
            return Ok(());
        }
        ensure!(
            !self
                .lock
                .packages
                .values()
                .any(|other| other.name.eq_ignore_ascii_case(&pin.name)),
            "two repositories provide {}",
            pin.name
        );
        self.paths.insert(id.into(), route);
        self.lock.packages.insert(id.into(), pin);
        self.active.push(id.into());
        for (child, request) in &manifest.dependencies {
            self.visit(child, request)?;
        }
        self.active.pop();
        self.ordered.push(manifest);
        Ok(())
    }

    fn source(&mut self, id: &str, req: &Selection, old: Option<&Pin>) -> Result<(Manifest, Pin)> {
        let cache = cache()?;
        let download = tempfile::tempdir_in(&cache)?;
        let mut dir = download.path().to_owned();
        if let Some(pin) = old {
            ensure!(
                valid_hex(&pin.source_sha256, 64) && valid_hex(&pin.commit, 40),
                "invalid lockfile digest or commit"
            );
            if let Selection::Branch { commit, .. } = req {
                ensure!(&pin.commit == commit, "branch pin mismatch");
            }
            let saved = cache.join(&pin.source_sha256);
            if saved.is_dir() {
                dir = saved;
            }
        }
        let commit = if dir == download.path() {
            ensure!(!self.offline, "offline cache miss for {id}");
            let (repo, commit) =
                Repo::fetch(id, req, old.map(|p| p.commit.as_str()), &mut self.budget)?;
            fs::write(dir.join("objcpm.json"), repo.file(&commit, "objcpm.json")?)?;
            let m = Manifest::read(&dir)?;
            let mut total = 0;
            for path in m
                .sources
                .iter()
                .chain(&m.headers)
                .map(String::as_str)
                .chain(["LICENSE"])
            {
                let dest = dir.join(path);
                fs::create_dir_all(dest.parent().unwrap())?;
                ensure!(
                    std::time::Instant::now() < self.deadline,
                    "install timed out"
                );
                let bytes = repo.file(&commit, path)?;
                total += bytes.len();
                ensure!(total <= 128 * 1024 * 1024, "package exceeds 128 MiB");
                fs::write(dest, bytes)?;
            }
            commit
        } else {
            old.unwrap().commit.clone()
        };
        let m = Manifest::read(&dir)?;
        ensure!(m.kind == Kind::Library, "{id} is not a library");
        let sha = copy_package(
            &mut self.budget,
            &dir,
            &self.stage.join("packages").join(&m.name),
            &m,
        )?;
        let pin = Pin {
            name: m.name.clone(),
            commit,
            source_sha256: sha,
            dependencies: m.dependencies.clone(),
        };
        ensure!(
            old.is_none_or(|o| o == &pin),
            "contents differ from lockfile for {id}"
        );
        if dir == download.path() {
            let dest = cache.join(&pin.source_sha256);
            if let Err(e) = fs::rename(&dir, &dest)
                && !dest.is_dir()
            {
                return Err(e.into());
            }
        }
        Ok((m, pin))
    }
}
