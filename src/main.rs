mod apple;
mod archive;
mod binary;
mod cmake;
mod git;
mod init;
mod model;
mod project;
mod resolve;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use model::*;
use resolve::{Lock, Resolver};
use std::{fs, path::Path};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create an app or library in the current folder
    Init {
        #[arg(long)]
        app: Option<String>,
        #[arg(long)]
        library: Option<String>,
        /// Write only objcpm.json for an existing app
        #[arg(long, requires = "app")]
        existing: bool,
    },
    /// Pin an exact tag or a branch with a full commit
    Add {
        id: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        commit: Option<String>,
        /// Import a release asset using a checked JSON recipe
        #[arg(long, requires = "tag")]
        binary: Option<std::path::PathBuf>,
    },
    /// Remove a direct dependency
    Remove { id: String },
    /// Resolve and generate the project integrations
    Install {
        #[arg(long)]
        locked: bool,
        #[arg(long)]
        offline: bool,
    },
    /// Print the locked dependency graph
    Tree,
    /// Check local package files
    Check,
    /// Build and run a small Objective-C app
    Doctor,
}

fn tree(
    deps: &Dependencies,
    lock: &Lock,
    depth: usize,
    visited: &mut std::collections::HashSet<String>,
) -> Result<()> {
    for id in deps.keys() {
        let pin = lock.packages.get(id).context("incomplete lockfile")?;
        println!("{}{id} {}", "  ".repeat(depth), pin.commit);
        if visited.insert(id.clone()) {
            tree(&pin.dependencies, lock, depth + 1, visited)?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let cmd = Cli::parse().cmd;
    let dir = Path::new(".");
    if matches!(cmd, Cmd::Doctor) {
        return init::doctor();
    }
    let guard = fs::File::open(dir)?;
    guard
        .try_lock()
        .context("another objcpm command is running")?;
    project::preflight()?;
    if let Cmd::Init {
        app,
        library,
        existing,
    } = cmd
    {
        return match (app, library) {
            (Some(n), None) => init::init(dir, &n, Kind::App, existing),
            (None, Some(n)) => init::init(dir, &n, Kind::Library, false),
            _ => bail!("choose --app NAME or --library NAME"),
        };
    }
    let mut root = Manifest::read(dir)?;
    if matches!(cmd, Cmd::Check) {
        if root.kind == Kind::Library {
            ensure!(Path::new("LICENSE").is_file(), "missing LICENSE");
        }
        for file in root.headers.iter().chain(&root.sources) {
            ensure!(
                Path::new(file).is_file()
                    && !Path::new(file).is_symlink()
                    && fs::canonicalize(file)?.starts_with(fs::canonicalize(dir)?),
                "missing or unsafe file: {file}"
            );
        }
        println!("{}: ok", root.name);
        return Ok(());
    }
    let file = Path::new("objcpm.lock");
    let old: Lock = if file.exists() {
        let l: Lock = serde_json::from_slice(&fs::read(file)?)?;
        ensure!(l.format == 1, "unsupported lockfile");
        l
    } else {
        Lock::default()
    };
    let mut edit = false;
    let mut refresh = false;
    let mut offline = false;
    match cmd {
        Cmd::Add {
            id,
            tag,
            branch,
            commit,
            binary,
        } => {
            let selection = match (tag, branch, commit) {
                (Some(tag), None, None) => {
                    if let Some(path) = binary {
                        Selection::Binary {
                            tag,
                            binary: serde_json::from_slice(&fs::read(path)?)?,
                        }
                    } else {
                        Selection::Tag { tag }
                    }
                }
                (None, Some(branch), Some(commit)) => Selection::Branch { branch, commit },
                _ => bail!("use --tag TAG or --branch BRANCH --commit FULL_ID"),
            };
            root.dependencies.insert(id, selection);
            root.validate()?;
            edit = true;
        }
        Cmd::Remove { id } => {
            ensure!(
                root.dependencies.remove(&id).is_some(),
                "no direct dependency {id}"
            );
            edit = true;
        }
        Cmd::Install {
            locked,
            offline: no_network,
        } => {
            offline = no_network;
            refresh = !file.exists() || resolve::digest(&root)? != old.manifest_sha256;
            ensure!(
                !locked || !refresh,
                "missing or stale objcpm.lock. run objcpm install to regenerate it"
            );
        }
        Cmd::Tree => {
            ensure!(
                resolve::digest(&root)? == old.manifest_sha256,
                "missing or stale lockfile"
            );
            return tree(&root.dependencies, &old, 0, &mut Default::default());
        }
        _ => unreachable!(),
    }
    let stage = tempfile::Builder::new()
        .prefix(".objcpm-stage-")
        .tempdir_in(dir)?;
    let r = Resolver::resolve(&root, &old, offline, stage.path())?;
    if !edit && !refresh {
        ensure!(r.lock == old, "unexpected lockfile change");
    }
    cmake::generate(stage.path(), &r.ordered, &r.binaries, &r.lock)?;
    if cfg!(target_os = "macos") {
        apple::generate(stage.path(), &r)?;
    }
    tree(&root.dependencies, &r.lock, 0, &mut Default::default())?;
    project::publish(
        stage.path(),
        edit.then_some(&root),
        (edit || refresh).then_some(&r.lock),
    )?;
    println!("installed {} package(s)", r.lock.packages.len());
    Ok(())
}
