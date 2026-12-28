// Only read git objects. Never check out files, run project scripts or use a user's credentials.
use crate::model::{Selection, valid_hex, valid_id};
use anyhow::{Context, Result, ensure};
use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
use std::{
    fs,
    io::{Read, Seek},
    os::unix::process::CommandExt,
    process::Command,
    time::{Duration, Instant},
};

const GIT_LIMIT: u64 = 256 * 1024 * 1024;

fn disk_usage(path: &std::path::Path) -> Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            total += disk_usage(&entry.path())?;
        } else {
            match entry.metadata() {
                Ok(metadata) => total += metadata.len(),
                // Git renames temporary packs while we monitor the fetch.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
        }
        if total > GIT_LIMIT {
            break;
        }
    }
    Ok(total)
}

pub struct Repo(tempfile::TempDir);

impl Repo {
    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        let mut cmd = Command::new("git");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(k);
            }
        }
        let mut out = tempfile::tempfile()?;
        let mut err = tempfile::tempfile()?;
        let mut child = cmd
            .current_dir(self.0.path())
            .env("HOME", self.0.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", "https")
            .env("GIT_NO_LAZY_FETCH", "1")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "http.followRedirects=false",
                "-c",
                "fetch.unpackLimit=1",
                "-c",
                "gc.auto=0",
                "-c",
                "http.lowSpeedLimit=100",
                "-c",
                "http.lowSpeedTime=30",
            ])
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(err.try_clone()?)
            .process_group(0)
            .spawn()
            .context("could not start git")?;
        let mut delay = 1;
        let deadline = Instant::now() + Duration::from_secs(120);
        let status = loop {
            let status = child.try_wait()?;
            let within_budget = out.metadata()?.len() <= 16 * 1024 * 1024
                && err.metadata()?.len() <= 1024 * 1024
                && (args[0] != "fetch" || disk_usage(self.0.path()).is_ok_and(|n| n <= GIT_LIMIT));
            if Instant::now() >= deadline || !within_budget {
                if status.is_none() {
                    let _ = killpg(Pid::from_raw(child.id() as i32), Signal::SIGKILL);
                    child.wait()?;
                }
                anyhow::bail!("git {} exceeded the time or storage limit", args[0]);
            }
            if let Some(s) = status {
                break s;
            }
            std::thread::sleep(Duration::from_millis(delay));
            delay = (delay * 2).min(50);
        };
        err.rewind()?;
        let mut message = vec![];
        err.take(8192).read_to_end(&mut message)?;
        ensure!(
            status.success(),
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&message).trim()
        );
        out.rewind()?;
        let mut data = vec![];
        out.take(16 * 1024 * 1024 + 1).read_to_end(&mut data)?;
        ensure!(data.len() <= 16 * 1024 * 1024, "git output too large");
        Ok(data)
    }

    pub fn fetch(
        id: &str,
        selection: &Selection,
        pinned: Option<&str>,
        budget: &mut crate::resolve::Budget,
    ) -> Result<(Self, String)> {
        ensure!(valid_id(id), "invalid github repository");
        selection.validate()?;
        let repo = Self(tempfile::tempdir()?);
        repo.run(&["init", "--bare", "-q", "--template="])?;
        let reference = selection.reference();
        let target = match selection {
            Selection::Branch { .. } if pinned.is_some() => pinned.unwrap(),
            _ => &reference,
        };
        let url = format!("https://{id}.git");
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "--filter=blob:limit=16777217",
        ];
        if !matches!(selection, Selection::Branch { .. }) || pinned.is_some() {
            args.push("--depth=1");
        }
        // Keep objects packed so the fetch budget can be checked while Git runs.
        repo.run(&["remote", "add", "origin", &url])?;
        args.extend(["origin", target]);
        repo.run(&args)
            .with_context(|| format!("cannot fetch {target} from public repository {id}"))?;
        // Disable promisor fetches even on older Git versions. Missing blobs must fail locally.
        let used = disk_usage(repo.0.path())?;
        budget.charge(used)?;
        repo.run(&["remote", "remove", "origin"])?;
        let head = String::from_utf8(repo.run(&["rev-parse", "FETCH_HEAD^{commit}"])?)?
            .trim()
            .to_owned();
        ensure!(valid_hex(&head, 40), "expected a full git commit id");
        let resolved = match selection {
            Selection::Tag { .. } | Selection::Binary { .. } => head,
            Selection::Branch { branch, commit } => {
                ensure!(
                    repo.run(&["cat-file", "-t", commit])? == b"commit\n",
                    "expected a commit object"
                );
                repo.run(&["merge-base", "--is-ancestor", commit, &head])
                    .with_context(|| format!("{commit} is not on {branch}"))?;
                commit.clone()
            }
        };
        ensure!(
            pinned.is_none_or(|old| old == resolved),
            "tag moved for {id}: expected {}, found {resolved}",
            pinned.unwrap_or_default()
        );
        Ok((repo, resolved))
    }

    pub fn file(&self, commit: &str, path: &str) -> Result<Vec<u8>> {
        let entry = String::from_utf8(self.run(&["ls-tree", commit, "--", path])?)?;
        ensure!(
            entry.starts_with("100644 blob ") || entry.starts_with("100755 blob "),
            "missing or non-regular file: {path}"
        );
        let object = format!("{commit}:{path}");
        let size = String::from_utf8(self.run(&["cat-file", "-s", &object])?)?;
        ensure!(
            size.trim().parse::<u64>()? <= 16 * 1024 * 1024,
            "{path} exceeds 16 MiB"
        );
        self.run(&["cat-file", "blob", &object])
    }
}
