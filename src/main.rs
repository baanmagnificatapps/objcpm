mod apple;
mod archive;
mod binary;
mod cmake;
mod git;
mod init;
mod input;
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

fn tree(lock: &Lock) -> Result<()> {
    use std::collections::HashSet;
    let mut stack = vec![lock.roots.keys()];
    let mut seen = HashSet::new();
    let mut active = Vec::new();
    let mut output = String::new();
    let mut edges = 0;
    while let Some(children) = stack.last_mut() {
        let Some(id) = children.next() else {
            stack.pop();
            active.pop();
            continue;
        };
        edges += 1;
        ensure!(
            active.len() < 64 && edges <= 4096 && !active.contains(&id),
            "cyclic or oversized dependency tree"
        );
        let pin = lock.packages.get(id).context("incomplete lockfile")?;
        output.push_str(&format!(
            "{}{id} {}\n",
            "  ".repeat(active.len()),
            pin.commit
        ));
        if seen.insert(id) {
            active.push(id);
            stack.push(pin.dependencies.keys());
        }
    }
    ensure!(
        seen.len() == lock.packages.len(),
        "unreachable lock entries"
    );
    print!("{output}");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        let message = format!("{error:#}");
        eprintln!(
            "error: {}",
            message
                .chars()
                .flat_map(char::escape_debug)
                .collect::<String>()
        );
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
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
        let l: Lock = input::read(file, input::LOCK)?;
        l.validate()?;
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
                            binary: input::read(&path, input::MANIFEST)?,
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
                resolve::digest(&root)? == old.manifest_sha256 && old.roots == root.dependencies,
                "missing or stale lockfile"
            );
            return tree(&old);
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
    tree(&r.lock)?;
    project::publish(
        stage.path(),
        edit.then_some(&root),
        (edit || refresh).then_some(&r.lock),
    )?;
    println!("installed {} package(s)", r.lock.packages.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use resolve::Pin;
    #[test]
    fn reject_cycles_deep_graphs_and_invalid_pins() {
        let edge = |i| {
            Dependencies::from([(
                format!("github.com/example/p{i}"),
                Selection::Tag { tag: "test".into() },
            )])
        };
        let mut lock = Lock {
            format: 1,
            manifest_sha256: "0".repeat(64),
            roots: edge(0),
            ..Lock::default()
        };
        for i in 0..70 {
            lock.packages.insert(
                format!("github.com/example/p{i}"),
                Pin {
                    name: format!("P{i}"),
                    commit: "a".repeat(40),
                    source_sha256: "e".repeat(64),
                    dependencies: if i == 69 {
                        Dependencies::new()
                    } else {
                        edge(i + 1)
                    },
                },
            );
        }
        lock.validate().unwrap();
        assert!(tree(&lock).is_err());
        let id = "github.com/example/p0";
        lock.packages.get_mut(id).unwrap().dependencies = edge(0);
        assert!(tree(&lock).is_err());
        lock.packages.get_mut(id).unwrap().commit = "\x1b[31m".into();
        assert!(lock.validate().is_err());
    }

    #[test]
    fn bounded_inputs_and_cumulative_bytes() {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), b"{} ").unwrap();
        assert!(input::read::<serde_json::Value>(file.path(), 2).is_err());
        assert!(input::read::<serde_json::Value>(file.path(), 3).is_ok());
        let mut budget = resolve::Budget(10);
        budget.charge(6).unwrap();
        assert!(budget.charge(5).is_err());
    }

    #[test]
    fn reject_duplicate_keys_in_maps() {
        let m = r#"{"name":"Test","format":1,"kind":"app","dependencies":{"github.com/a/b":{"tag":"v1"},"github.com/a/b":{"tag":"v2"}}}"#;
        assert!(serde_json::from_str::<Manifest>(m).is_err());
        let m =
            r#"{"name":"Test","format":1,"kind":"app","platforms":{"ios":"15.0","ios":"16.0"}}"#;
        assert!(serde_json::from_str::<Manifest>(m).is_err());
    }
}
