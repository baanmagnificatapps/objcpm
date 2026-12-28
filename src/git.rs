// Only read git objects. Never check out files, run project scripts or use a user's credentials.
use crate::model::{Selection, valid_hex, valid_id};
use anyhow::{Context, Result, ensure};
use std::process::Command;

pub struct Repo(tempfile::TempDir);

impl Repo {
    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        let mut cmd = Command::new("git");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(k);
            }
        }
        let output = cmd
            .current_dir(self.0.path())
            .env("HOME", self.0.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", "https")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "http.followRedirects=false",
                "-c",
                "http.lowSpeedLimit=100",
                "-c",
                "http.lowSpeedTime=30",
            ])
            .args(args)
            .output()
            .context("could not start git")?;
        ensure!(
            output.status.success(),
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Ok(output.stdout)
    }

    pub fn fetch(id: &str, selection: &Selection, pinned: Option<&str>) -> Result<(Self, String)> {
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
        // The promisor remote lets git retrieve individual declared files lazily.
        repo.run(&["remote", "add", "origin", &url])?;
        args.extend(["origin", target]);
        repo.run(&args)
            .with_context(|| format!("cannot fetch {target} from public repository {id}"))?;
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
