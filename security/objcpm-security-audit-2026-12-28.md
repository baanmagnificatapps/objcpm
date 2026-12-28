# objcpm 0.5.0 — Security audit

**Report ID:** OBJCPM-SA-2026-12-28-01
**Status:** Final
**Overall risk:** Medium
**Report date:** 2026-12-28
**Target:** objcpm 0.5.0, tag `v0.5.0`, commit `c8ad0dd5f0cc0c40fa17d30b4e03a034e7398078`
**Report version:** 1.0

## Executive summary

This audit covered the complete tracked source tree at the v0.5.0 tag: the Rust CLI,
its Git and binary-package import paths, archive extraction, generated CMake/Swift
files, the local project journal, shell packaging, and the locked dependency set.
No application source was changed during the audit.

The core confinement logic is generally carefully written. I found no
unauthenticated remote command execution, no outside-project file write through a
package's declared paths, no generated-CMake/Swift injection, and no archive path
traversal in the custom extractors. Git is invoked without a shell, with a scrubbed
environment and without checkout or hooks. Manifest, path, name, ref, and filename
allowlists are unusually strict, and the content-addressed lock checks are mostly
sound.

There are **two Medium, three Low, and four Informational findings**; there are no
Critical or High findings in the context of this tool. The two matters to address
first are:

1. A repository can ship a pre-seeded `.objcpm-previous/` recovery journal. Every
   non-`doctor` command trusts it and restores it **before** reading or validating
   the checked-out manifest and lock. A normal-looking manifest and lock can
   therefore be replaced by attacker-supplied ones while `objcpm install --locked`
   still exits successfully.
2. The locked `zip` 6.0.0 crate has reachable algorithmic-complexity denial of
   service in `ZipArchive::new()`, which runs before objcpm's entry-count and
   expanded-size limits. A release-build harness using the exact locked features
   spent 5.26 seconds opening an 81.6 KB archive on the audit machine. Public
   upstream reports describe a 400 KB file taking about four minutes. The
   package download timeout does not cover this CPU time.

The highest-impact integrity issue is constrained: the recovery-journal attack
requires control of files in the root project (for example a malicious pull
request or compromised repository). It does not cross a privilege boundary
against an already fully trusted application repository. It does, however,
silently bypass source review and the meaning of a locked, unchanged manifest.

### Findings at a glance

| ID | Severity | Finding | Confidence |
|---|---|---|---:|
| OBJCPM-2026-01 | **Medium** | Committed crash-recovery journal replaces the reviewed manifest/lock and passes `--locked` | High |
| OBJCPM-2026-02 | **Medium** | Reachable `ZipArchive::new()` CPU denial of service through locked `zip` 6.0.0 | High |
| OBJCPM-2026-03 | **Low** | `tree` trusts unvalidated lock strings and recursion depth; terminal escape injection and process-abort DoS | High |
| OBJCPM-2026-04 | **Low** | Git's blob-size filter is bypassed by lazy fetch; Git I/O has no enforceable total budget | High |
| OBJCPM-2026-05 | **Low** | Per-package limits leave unbounded aggregate install cost, and manifest/lock reads have no size cap | High |
| OBJCPM-2026-06 | **Informational** | XCFramework signature verification confirms a seal, not a trusted publisher; ad-hoc signatures pass | High |
| OBJCPM-2026-07 | **Informational** | Duplicate JSON map keys are accepted with last-wins semantics | High |
| OBJCPM-2026-08 | **Informational** | Local release artifacts are unsigned/unnotarized and publish no verification material | High |
| OBJCPM-2026-09 | **Informational** | `--locked` is a consistency check, not authenticity; lock-only edits can select cached content | High |

**Counting convention:** severity is contextual to objcpm 0.5.0, its supported
workflows, and the documented public-GitHub trust model. Upstream CVSS scores are
shown where they differ. "Informational" means a real, actionable trust or
hardening issue with no standalone exploit established in this version.

### Prioritized actions

| Priority | Action | Finding |
|---|---|---:|
| P1 | Move the recovery journal outside the checked-out tree (for example under `.git/`) or require an explicit, trusted recovery token before restoring anything | 01 |
| P1 | Upgrade `zip` from 6.0.0 to the current 9.x release (9.10.1 at audit time) and add a gate that checks both OSV/RustSec and the upstream repository's advisory feed | 02 |
| P1 | Validate the complete lock before `tree`, replace recursive printing with a bounded traversal, and escape every untrusted value written to a terminal | 03 |
| P2 | Enforce actual Git transfer/storage/time budgets, including promisor lazy fetches; add an aggregate install-stage budget | 04, 05 |
| P2 | Decide explicitly whether a trusted signing identity is required. If so, enforce it in code; in all cases, sign/notarize distributed artifacts and publish verification instructions | 06, 08 |
| P3 | Reject duplicate JSON map keys, cap manifest/lock input sizes, and add regression/fuzz coverage for the cases in this report | 03, 05, 07 |

## 1. Audit scope, metadata, and method

### 1.1 Audit metadata

| Field | Value |
|---|---|
| Audit date and time zone | 2026-12-28, Asia/Bangkok (UTC+07:00) |
| Audit window | 16:46–17:04 local time |
| Repository | `/Users/stephenbodnar/objcpm` |
| Revision audited | `main` at `c8ad0dd5f0cc0c40fa17d30b4e03a034e7398078` (tag `v0.5.0`) |
| Working tree at start | Clean; no tracked changes |
| Primary reviewer | DeepSeek Harness agent (`lead`) |
| Model | `deepseek-flash` |
| Model provider | `deepseek-official` |
| Reasoning effort | `max` |
| Harness | DeepSeek Harness desktop profile |
| Independent review passes | Two context-isolated reviewer passes (source and archive/dependency); lead revalidated the reported issues against source and dynamic evidence |
| Audit host | Apple MacBook Air, model identifier Mac15,12 |
| CPU | Apple M3, 8 cores (4 performance, 4 efficiency), arm64 |
| Memory | 16 GiB |
| Operating system | macOS 27.0 (build 26A428), Darwin 27.0.0 |
| Rust toolchain | rustc 1.100.1, cargo 1.100.1 (Homebrew) |
| Git | 2.54.0 (Apple Git-157) |
| C/C++/Objective-C toolchain | Apple clang 21.0.0; Xcode 27.1 |
| CMake | 4.5.1 |
| Source corpus | 27 tracked files, 3,142 lines: 1,499 Rust lines, 37 lines of generated-runtime CMake, plus tests, scripts, docs, and lockfile |
| Dependency snapshot | `Cargo.lock` has 67 dependency entries plus objcpm; `cargo tree --locked` reports 55 active normal-graph nodes including objcpm |
| State of deliverables | This report and `security_log.md` are the only repository additions; source is unchanged |

### 1.2 Scope

In scope:

- Every tracked file: all of `src/`, `Cargo.toml`, `Cargo.lock`, tests, `scripts/package.sh`,
  `examples/agentgraph.json`, `README.md`, and the historical `PLAN.md`.
- Manifest, lockfile, dependency-resolution, cache, journal/publish, generated
  CMake/Swift, Git-object import, binary download, and archive-extraction paths.
- The active and optional locked Rust dependencies, including upstream advisories
  published through the audit date.
- Release-packaging and test workflow security properties visible in the repository.

Out of scope:

- Full builds/runs of the iOS device, simulator, ServerKit, and Xcode consumer test
  suites. Those require external runtimes/SDKs and were not executed.
- A full Ubuntu host test. Linux-only code was reviewed statically; the archive
  and path logic was exercised on macOS.
- Security of GitHub itself, the host OS, the Rust compiler, system Git, system
  clang/CMake, and the upstream crates' complete source trees. Known-advisory
  coverage, not a line-by-line audit of each dependency, was used.
- Fuzzing, formal verification, or proof that no other bug exists.
- Publishing, notarization, and release-account compromise procedures (none are
  implemented in the repository).

### 1.3 Trust model used for severity

**Trusted:** the audit host and its toolchain, the person invoking objcpm, the
operating system's filesystem permissions, TLS and the OS trust store, GitHub as
the hosting service, and the root application a developer intentionally chose
to check out. Network peers are not automatically trusted beyond authenticated
TLS and GitHub's transport.

**Untrusted input:** manifests and lockfiles from repositories, Git objects,
dependency repository names/tags/branches/commits, release assets, archive
entries, binary recipes, and package metadata. Those inputs are expected to be
malicious and are what the validations below defend against. The root
application repository is trusted in the ordinary model, but can be contributed
to by a third party; review-bypass issues that act before validation are still
reported.

**Deliberately trusted behavior:** installing a package means agreeing to compile
and link its source or use its binary. That code can execute at build/run time
with the developer's privileges. objcpm does not claim to sandbox package code.
The lock proves reproducibility against the first fetched content, not that the
author is benevolent.

**Local attacker:** a different local user without permission to write the
project, cache, or user toolchain is out of scope. A user who can write the
project or the user's `PATH` can already change build behavior; symlink races in
such a directory are not treated as remote vulnerabilities.

### 1.4 Method

1. Read all tracked source and workflow files; traced attacker-controlled values
   from JSON and archive bytes to filesystem, process, and generated-build-file sinks.
2. Inventoried process creation, filesystem writes, symlink operations, permission
   changes, environment handling, and bound checks across the first-party code.
3. Ran the existing quality gates and integration suites (results in Appendix C).
4. Queried OSV for every locked crate. Because the OSV response was incomplete for
   `zip`, also retrieved the upstream repository's complete security-advisory feed
   and triaged every record by version range and called API/feature.
5. Built small, isolated harnesses under `/tmp` to reproduce the recovery-journal
   bypass, `tree` output/stack behavior, lazy Git fetch behavior, and the `zip`
   constructor complexity issue. No test harness or malicious fixture was committed.
6. Rechecked source-line references and dynamic results after the review passes.

## 2. Severity definitions

| Severity | Meaning in this report |
|---|---|
| Critical | Practical unauthenticated compromise of the developer host or CI through an ordinary install, with major confidentiality/integrity impact. |
| High | Serious boundary bypass or sustained availability impact under realistic use, with little pre-existing attacker control. |
| Medium | A real boundary/review bypass or bounded denial of service, or a security property materially weaker than its documentation implies. |
| Low | Limited-impact output/availability issue, defense-in-depth gap, or an exploit needing notable preconditions or already-strong attacker access. |
| Informational | Actionable trust-model, hardening, or operational issue; no standalone exploit established in this version. |

## 3. Findings

### OBJCPM-2026-01 — Committed recovery journal can replace reviewed manifest and lock while passing `--locked`

**Severity:** Medium · **Confidence:** High · **Status:** Confirmed

**Locations:** [`src/main.rs:92`](../src/main.rs#L92), [`src/project.rs:27-53`](../src/project.rs#L27-L53), [`src/main.rs:121-127`](../src/main.rs#L121-L127), [`src/main.rs:170-190`](../src/main.rs#L170-L190)

#### What happens

`main` calls `project::recover()` before it reads `objcpm.json` (line 105) or
`objcpm.lock` (line 123). `recover()` treats a working-tree directory named
`.objcpm-previous` as a local crash-recovery journal:

- A regular file `.objcpm-previous/pending` enables the restore (lines 37-39).
- If a backup output exists (or a corresponding `.absent` marker exists), the
  current `objcpm.json`, `objcpm.lock`, or `.objcpm` is moved away and the
  backup file/directory is moved into its place (lines 40-50).
- The only checks are that top-level names are not symlinks and have the expected
  file/directory shape (lines 9-25). There is no check that this journal was
  created by a prior objcpm process in this checkout, or that it is not committed
  repository content.

`.objcpm-previous` is a normal directory in the working tree. The project
template tells developers to put it in `.gitignore`, but Git does not ignore
tracked files: a repository author can commit or force-add the directory. A
reviewer looking at `objcpm.json` and `objcpm.lock` sees clean, reviewed files;
the hidden journal replaces them at the start of the next objcpm command.

`--locked` does not restore a trust boundary after that substitution. It only
compares the restored manifest digest with the restored lock
([`src/main.rs:170-174`](../src/main.rs#L170-L174)); both come from the same
attacker-controlled backup. Resolution then finds the matching restored pin and
the subsequent full-lock comparison passes. In an offline run, the hidden
content only needs a matching pre-existing cache entry. The reproduction below
used that path; a normal online run can fetch the hidden dependency instead.

#### Reproduction

In a disposable checkout:

1. Create a clean `Victim` app whose visible `objcpm.json` has `"dependencies": {}`
   and whose lock matches it.
2. In a separate seed app, generate a valid manifest/lock pair that adds one
   dependency (`github.com/example/a`, tag `v1`) and populate the cache with it.
3. Put that pair in `.objcpm-previous/objcpm.json` and
   `.objcpm-previous/objcpm.lock`, add empty `.objcpm-previous/pending` and
   `.objcpm-previous/.objcpm.absent` files, and leave the visible manifest/lock
   untouched.
4. Run `objcpm install --locked --offline`.

Observed result: exit 0; the visible manifest's dependencies changed from `{}` to
`{"github.com/example/a": {"tag": "v1"}}`; the backup was consumed; and the command
reported `installed 1 package(s)`. The lock was internally consistent after the
swap, so every `--locked` check passed. This used a temporary local Git fixture
and did not touch the audited repository.

#### Impact and preconditions

- A fresh checkout can hide dependency changes in ignored recovery state. A
  developer who reviews the root manifest/lock or relies on `--locked` can build
  the hidden dependency instead.
- A pre-seeded `.objcpm-previous/.objcpm` can also be restored before a simple
  `objcpm tree` or `objcpm check`, planting a CMake file that a subsequent
  configure step would include. An `install` command regenerates `.objcpm`, so
  the manifest/lock part of the reproduction does not depend on that.
- The attacker must control the root project's tracked files (for example a
  malicious pull request or compromised repository). They cannot use a dependency
  repository alone to write the root journal. For that reason this is not rated
  High: a contributor who can change the root project can also alter its source
  or CMake files. It is Medium because it silently defeats review and the
  documented lock workflow rather than merely doing something visibly malicious.

#### Recommended remediation

1. Do not restore from a location contained in the checked-out tree. Put the
   pending transaction and backups in clone-local, untracked state such as
   `.git/objcpm/` (or a user state/cache directory keyed by the canonical worktree
   path), and use a per-transaction nonce that remote content cannot predict.
2. If the current journal location must remain, never auto-recover on a fresh
   checkout. Require an explicit recovery command and show a diff. At minimum,
   refuse to use a `.objcpm-previous` that is present in the Git index.
3. Add a regression test where a clean visible manifest is accompanied by a
   committed backup and a clean-looking lock; the command must refuse to restore
   without trusted local evidence.

### OBJCPM-2026-02 — Reachable constructor-time CPU DoS through locked `zip` 6.0.0

**Severity:** Medium in objcpm's context (upstream rates the main issue High, CVSS 7.5) · **Confidence:** High · **Status:** Confirmed

**Locations:** [`Cargo.toml:18`](../Cargo.toml#L18), [`Cargo.lock:564-575`](../Cargo.lock#L564-L575), [`src/binary.rs:84`](../src/binary.rs#L84), [`src/archive.rs:29-30`](../src/archive.rs#L29-L30)

#### What happens

`Cargo.toml` selects `zip = "6"` and the lock resolves **zip 6.0.0**.
`archive::extract` calls `zip::ZipArchive::new(file)` on every macOS binary
archive before it checks the 20,000-entry count (line 30) or any expanded-size
budget (line 17). Constructor parsing is therefore completely unbounded by
objcpm's archive guards.

`zip` 6.0.0 has multiple published constructor-time complexity advisories:

- **GHSA-w972-8m6f-772m** — `ZipArchive::new` does a quadratic ZIP64
  end-of-central-directory search. Upstream reports 99 KB ⇒ 8 s and 400 KB ⇒
  about 4 minutes, and says all releases from 2.2.2 through 9.6.0 are affected
  with default settings. Patched in 9.6.1.
- **GHSA-x2cq-c87r-5mfx** — unbounded decoy EOCD records and costly re-parsing of
  malformed central directories in `ZipArchive::new`. Fixed in 9.0.4.
- **GHSA-2vxq-ffpp-66cq** — superlinear CPU from many fake EOCD records in
  `ZipArchive::new`. Fixed in 9.0.4.

The original OSV `querybatch` call for this lockfile returned only 11 records
(seven distinct advisories) and did not include the first issue. The complete
GitHub repository advisory feed contained 50 records, 38 of which have version
ranges covering 6.0.0. This is an advisory-feed coverage gap, not an OSV parsing
error: the repository advisories for this project are more complete than its
OSV entries. The detailed triage is in Appendix A.

#### Reproduction

A tiny harness compiled against the exact locked `zip` 6.0.0 dependency/features
(`default-features = false`, `deflate-flate2-zlib-rs`) generated the overlapping
ZIP64 EOCD record input described by GHSA-w972 and called
`ZipArchive::new(Cursor::new(...))`:

| Input size | Result | Wall time (release build, Apple M3) |
|---:|---|---:|
| 24,020 bytes | `Err` | 0.105 s |
| 40,820 bytes | `Err` | 0.505 s |
| 81,620 bytes | `Err` | 5.260 s |

That is approximately quadratic growth; the error is returned only after the
CPU is consumed. The harness mirrors `archive.rs:29`: `new` is called before
objcpm can check `zip.len()` or decrement its extraction budget.

#### Impact and preconditions

- An attacker who controls a binary package recipe/release can make `objcpm
  install` (macOS path) consume seconds to many minutes of CPU on a small file.
  In CI, repeated or parallel jobs can be stalled or timed out.
- The 180-second `curl --max-time` in [`src/binary.rs:141-143`](../src/binary.rs#L141-L143)
  covers only download. It does not bound the subsequent archive parsing.
- The downloaded asset is authenticated by the SHA-256 in the recipe, which
  prevents an unrelated network attacker from substituting bytes. It does not
  help when the package author intentionally publishes the malicious archive.
- The Linux path uses the separate tar extractor and is not reached by these
  zip advisories.

#### Recommended remediation

1. Upgrade `zip` from 6.0.0 to **9.10.1** (the latest release at audit time).
   This is outside the current `^6` requirement, so update `Cargo.toml` as well
   as the lock and run the full suite. Current fixes cover the constructor
   advisories and the extraction advisories that are not currently reachable.
2. Keep features at the minimum actually needed (`default-features = false`,
   only the required deflate backend).
3. Add an advisory gate that queries both OSV/RustSec **and** the upstream
   repository's advisory feed. OSV alone missed three constructor DoS reports.
4. Where the API permits it, pass a known archive offset/configuration that
   avoids the vulnerable scan; regardless, enforce a process-level time and
   memory budget around extraction. Do not rely on `curl` limits for CPU.

### OBJCPM-2026-03 — `tree` trusts lock strings and recursion depth; terminal escape and process-abort DoS

**Severity:** Low · **Confidence:** High · **Status:** Confirmed

**Locations:** [`src/main.rs:66-79`](../src/main.rs#L66-L79), [`src/main.rs:176-181`](../src/main.rs#L176-L181), [`src/model.rs:160-186`](../src/model.rs#L160-L186), [`src/binary.rs:44-55`](../src/binary.rs#L44-L55)

#### What happens

`objcpm tree` checks only that the root manifest digest equals
`manifest_sha256` in the lock. It then prints `pin.commit` and dependency IDs
directly from the lock, without checking their format, length, or printable
characters. The lock package names, commits, and dependency map keys are not
validated by `Lock` deserialization. `tree` also recurses over
`pin.dependencies` with no depth or node cap; the 64/512 caps exist only in
`Resolver::visit`.

The same class of output handling exists in manifest validation diagnostics.
For example, an invalid dependency ID, platform name, asset key, or path is
interpolated raw (`"use a public ... id: {id}"`). A dependency manifest is
remote input.

#### Reproduction

- A lock with a valid root-manifest digest and an OSC 8 hyperlink sequence in
  `packages[root].commit` printed the escape bytes followed by
  `AAAAAAAA...` when `objcpm tree` was run. The captured stdout contained
  `\x1b]8;;https://example.invalid\x07click\x1b]8;;\x07`.
- A manifest with an invalid dependency ID containing `ESC [31m` produced the raw
  sequence in the error from `objcpm check`:
  `Error: use a public ... id: bad\x1b[31mID`.
- A 15,000-level dependency chain in a crafted lock aborted a debug build with
  stack overflow (exit 134, `thread 'main' has overflowed its stack`). A
  100,000-level chain aborted the release build the same way in 0.16 seconds
  (a 20,066,818-byte lock). Both aborts are deterministic process termination,
  not memory corruption.

#### Impact and preconditions

Terminal escape handling depends on the terminal/emulator. OSC 8 links, title
changes, cursor movement, clipboard sequences (for example OSC 52 where
supported), or log spoofing are plausible; this is not by itself arbitrary code
execution. `tree` is the documented inspection command, and `check`/`install`
error paths make the manifest cases reachable without a successful install.
The recursion issue only affects `tree`, not the bounded resolver.

#### Recommended remediation

1. Add a single `Lock::validate` used by `tree`, checking package IDs, package
   names, commit/digest hex lengths, dependency keys, and graph bounds; reject
   unknown/unexpected fields and control characters.
2. Replace recursive locking-tree output with an iterative traversal that
   enforces both maximum depth and total nodes. Do not print an entire parent
   chain's indentation without a cap.
3. Render every untrusted value for terminal/log display using an escaping
   formatter (for example `escape_default` or quoted/debug representation) in
   `tree` and in every validation error. This must include paths, IDs,
   platform names, and asset keys, not just tag/branch values.
4. Add regression tests with ESC/OSC bytes and a deep synthetic lock.

### OBJCPM-2026-04 — Git blob-size filter is bypassed by lazy fetch; no total Git I/O budget

**Severity:** Low · **Confidence:** High · **Status:** Confirmed

**Locations:** [`src/git.rs:56-70`](../src/git.rs#L56-L70), [`src/git.rs:95-107`](../src/git.rs#L95-L107), [`src/resolve.rs:225-241`](../src/resolve.rs#L225-L241)

#### What happens

The initial fetch asks Git for `--filter=blob:limit=16777217`, intending to avoid
large blobs. The subsequent `repo.file()` runs `git cat-file -s <commit>:<path>`
to enforce the 16 MiB per-file cap. In a partial clone, the blob is missing, so
Git's promisor remote **lazily fetches the full blob just to answer the size
query**. The 16 MiB check therefore happens after the undesigned download and
on-disk allocation, not before. `cat-file blob` then reads a second time.

In addition, the first fetch for a branch without a cached pin deliberately
omits `--depth=1` ([`src/git.rs:63-65`](../src/git.rs#L63-L65)) because it needs
the branch history for `merge-base --is-ancestor`. A hostile branch can
therefore require a large history/tree fetch. There is no timeout or pack-size
budget on the `git` subprocess; only Git's HTTP low-speed settings exist.

#### Reproduction

Using Git 2.54.0 and a bare local repository configured to allow partial-clone
filters:

1. Fetch with `--filter=blob:limit=16777217 --depth=1`: the bare repository was
   about 28 KiB on disk; a 24 MiB random blob was not present.
2. Run `git cat-file -s <commit>:Big.bin`: it reported `25165824` and the bare
   repository grew to about 24,624 KiB. Only then would objcpm reject the file
   for exceeding 16 MiB.

The same behavior was observed with a large, highly compressible blob. This is a
Git promisor behavior, not a custom filter bug.

#### Impact and preconditions

- A malicious dependency manifest can name an over-limit source path or ship an
  over-limit `objcpm.json`; objcpm fetches it before enforcing the cap. On
  GitHub, its per-file size limit bounds the practical peak for one blob, but
  that external limit is not part of objcpm's contract. The action can consume
  bandwidth/disk and time before failing.
- The uncapped first-fetch branch history can be much larger than any individual
  blob, and has no objcpm-side time/storage bound. This can stall CI.
- Availability only; no integrity or confidentiality boundary is crossed.

#### Recommended remediation

1. Do not rely on a promisor filter as a download cap. Enforce a process-level
   timeout plus a maximum Git object-store/cache growth budget around every Git
   command (including lazy backfills). Where available, use a protocol-v2
   `object-info`-style size query that does not materialize the blob, or fetch
   disclosed objects only through a bounded reader.
2. Add a smaller branch-resolution strategy, or explicitly cap the history and
   total pack size before fetching. Consider refusing branch-only ancestry proofs
   above a configured repository-size threshold and directing users to a tag.
3. Add a regression test with a local partial clone and an incompressible
   over-limit blob: the test should fail without materializing the blob.

### OBJCPM-2026-05 — Per-package limits leave aggregate install cost unbounded; metadata reads have no size cap

**Severity:** Low · **Confidence:** High · **Status:** Confirmed

**Locations:** [`src/resolve.rs:56-58`](../src/resolve.rs#L56-L58), [`src/resolve.rs:120-122`](../src/resolve.rs#L120-L122), [`src/archive.rs:17-19`](../src/archive.rs#L17-L19), [`src/binary.rs:139-143`](../src/binary.rs#L139-L143), [`src/model.rs:141-145`](../src/model.rs#L141-L145), [`src/main.rs:122-127`](../src/main.rs#L122-L127)

#### What happens

The resolver allows up to 512 unique `(id, selection)` visits and depth 64.
Each source package can stage up to 128 MiB; each binary archive expands to up
to 512 MiB; each download is up to 256 MiB. None of those limits is summed over
the install. With a hostile graph, the theoretical stage totals are therefore:

- source-only: 512 × 128 MiB = **64 GiB** (plus cache);
- binary: 512 × 512 MiB = **256 GiB** (plus downloads/cache).

No total file-count, stage-size, or disk-consumption check exists before
publication. The local `objcpm.json` and `objcpm.lock` are also read into memory
with `fs::read` before any size limit is applied. A committed multi-hundred-MiB
lock is effectively an input to deserialization; GitHub's own file limits are
not a substitute for an application limit.

#### Impact and preconditions

A malicious or compromised dependency graph (or a user running on an untrusted
checkout) can exhaust free disk/space before resolution fails or finishes.
This requires the user to install a graph containing the hostile package
selection and is availability-only. It is Low rather than a normal per-package
bypass because each component already has a cap.

Related bound note: the tar reader's 550 MiB `.take()` is on the
**decompressed** stream (`GzDecoder` → `.take`). GNU longname/longlink/PAX
extension bodies consume that shared stream budget but are not charged against
the 512 MiB regular-file budget. The maximum is bounded (about 550 MiB) rather
than unbounded, but peak allocation can exceed the advertised 512 MiB file
budget. If a strict 512 MiB process memory bound is intended, account for
extension metadata too.

#### Recommended remediation

1. Add an install-wide budget for staged bytes, extracted bytes, file count, and
   downloads; fail before crossing it. Apply it in `copy_package`, binary
   extraction, and after every package.
2. Bound root `objcpm.json` and `objcpm.lock` file size before reading/parsing;
   reject oversized files with a clear error. Bound individual name/tag/version
   string lengths where the schema allows arbitrary text.
3. Add a tar-specific budget that charges extension-header allocations; do not
   rely only on the global compressed/decompressed stream cap.
4. Add a regression test with a graph near the allowed node count that asserts a
   small global stage limit aborts early.

### OBJCPM-2026-06 — XCFramework signature verification has no signer anchor; ad-hoc signatures pass

**Severity:** Informational · **Confidence:** High · **Status:** Confirmed
**Location:** [`src/binary.rs:86-98`](../src/binary.rs#L86-L98)

`codesign --verify --deep --strict` is run on the extracted `.xcframework`.
That verifies that a signature is structurally valid and its sealed resources
are intact. It does **not** require a Developer ID, the package publisher's
Team ID, or Gatekeeper/notarization approval. In a local check, a minimal
freshly created framework signed with the ad-hoc identity `-` passed
`/usr/bin/codesign --verify --deep --strict` with exit 0; `codesign -dvv`
reported `Signature=adhoc` and `TeamIdentifier=not set`.

The actual integrity anchor for a binary import is the SHA-256 in the recipe,
which is in turn in the reviewed root manifest. The signature check adds
protection against corruption inside an already-signed bundle, but no
publisher-authenticity property beyond that anchor. README wording
("verifies the XCFramework signature") is technically accurate but can be read
as identity verification.

**Action:** Decide and document whether publisher identity is required. If it
is, carry an expected Team ID in the reviewed recipe and enforce it (for
example by reading `codesign -d --verbose=4` output and checking
`TeamIdentifier`, or an equivalent security requirement), and consider an
explicit notarization/Gatekeeper assessment. If it is not, state clearly that
the manifest hash is the sole trust anchor and that any valid/ad-hoc signature
is accepted. Do not use a valid signature as a reason to skip recipe review.

### OBJCPM-2026-07 — Duplicate JSON map keys are accepted with last-wins semantics

**Severity:** Informational · **Confidence:** High · **Status:** Confirmed
**Locations:** [`src/model.rs:30`](../src/model.rs#L30), [`src/model.rs:136-137`](../src/model.rs#L136-L137), [`src/binary.rs:17`](../src/binary.rs#L17)

The manifest uses `BTreeMap` for `dependencies`, `platforms`, and a recipe's
`assets`. Deserialization accepts duplicate keys inside those JSON objects and
keeps the last value. `objcpm check` exited 0 for a manifest containing the same
dependency ID twice with different tags (`v1` first, `v2` last). In contrast,
duplicate top-level fields of a struct are correctly rejected by serde.

This is a parser/review ambiguity: a human or another JSON tool that reads the
first occurrence can see a different dependency or platform than objcpm uses.
The semantic digest and lock record the final parsed (last) value, so this is
not a hash bypass by itself.

**Action:** Reject duplicate keys in every untrusted JSON map (manifest,
lock, recipe) with a custom visitor or a pre-parse duplicate-key check. Add a
regression test for duplicate dependency IDs and platforms.

### OBJCPM-2026-08 — Distribution artifacts are unsigned and publish no verification material

**Severity:** Informational (operational; becomes more important if artifacts are publicly distributed) · **Confidence:** High · **Status:** Confirmed
**Locations:** [`scripts/package.sh:14-38`](../scripts/package.sh#L14-L38), [`README.md:16-31`](../README.md#L16-L31), [`README.md:227`](../README.md#L227)

`scripts/package.sh` creates a macOS `.tar.gz` and an Ubuntu `.deb` locally, but
does not sign or notarize them, and the repository contains no checksum or
signature publication workflow. The README explicitly describes them as local
builds that are not published, notarized, or signed with a distribution
identity. The historical `PLAN.md` lists signed/notarized installers as an
aspiration.

If these artifacts are distributed as release downloads, HTTPS/GitHub is the
only integrity control; a user who downloads and extracts the archive, or runs
`sudo apt install ./objcpm_*.deb`, has no independent way to authenticate the
bytes. This is not a current code-execution finding because the repository
does not implement a public release pipeline. It should be resolved before
users are directed to install prebuilt artifacts rather than build from the
locked source.

**Action:** If distributing binaries, sign and notarize the macOS artifact,
sign the Debian package or publish it through an authenticated apt repository,
and publish signed SHA-256 manifests with verification instructions. Add a
release check that verifies signatures before upload.

### OBJCPM-2026-09 — `--locked` is a consistency check, not lock authenticity; cache lookup does not bind commit to content

**Severity:** Informational (trust-model clarification) · **Confidence:** High · **Status:** Confirmed
**Locations:** [`src/resolve.rs:127-137`](../src/resolve.rs#L127-L137), [`src/resolve.rs:205-221`](../src/resolve.rs#L205-L221), [`src/resolve.rs:243-258`](../src/resolve.rs#L243-L258), [`src/resolve.rs:148-164`](../src/resolve.rs#L148-L164)

The lock is treated as trusted state. `--locked` checks that the manifest's
digest matches `manifest_sha256` and, after re-resolution, that the constructed
lock equals the stored lock. It does not prove that the stored lock was
reviewed, authentic, or that a lock-only edit is benign.

Concretely, on a cache hit `source()` selects `cache.join(source_sha256)` and
uses `old.commit` without proving that this commit produced those cached files.
An attacker who can edit only `objcpm.lock` can keep the reviewed root manifest
and manifest digest, replace a package pin with the name/hash/dependencies of
some previously cached source package, and have a `--locked` run accept it.
The binary branch likewise copies any 40-hex `old.commit` without rechecking it
against the tag when the lock is reused; the commit is metadata there and does
not affect the checksum-checked asset. These are not remote dependency attacks:
the attacker needs write access to the root lockfile. They matter only if the
lockfile is considered less trustworthy than the manifest.

**Action:** Document that reviewing and trusting `objcpm.lock` is mandatory and
that `--locked` does not authenticate it. If lock-only integrity is in the
threat model, sign the lock/commit or require online re-resolution of a
provenance record. At minimum, document that offline/cache reuse proves
content-hash consistency, not that the stored commit produced those bytes, and
avoid implying that the cached pin's commit was reverified.

## 4. Dependency audit

### 4.1 Feeds queried

The live OSV `querybatch` call covered all 67 non-root locked package versions.
It returned advisories for one package, `zip` 6.0.0: 11 records representing
seven distinct GHSA/RustSec advisories.

Because the record set was incomplete for this project, the GitHub repository
security-advisory API was also queried on 2026-12-28. It returned **50**
published advisories for `zip`; **38** have version ranges covering 6.0.0 after
accounting for the stated patched versions (two records have blank package
metadata in the API and were evaluated by their version range and subject).
No OSV records were returned for the other 66 locked packages.

The latest `zip` release at audit time was **9.10.1**. That release includes the
fixes for all 38 version-applicable repository advisories, so it is the
appropriate target. The lock is pinned to 6.0.0 and the Cargo requirement is
`^6`, so a plain `cargo update` cannot cross to the fixed major.

### 4.2 Reachability result

The advisories split into the following dispositions (full IDs in Appendix A):

| Disposition among the 38 advisories that cover 6.0.0 | Count | Reason |
|---|---:|---|
| Requires `ZipArchive::new()` and is reachable in objcpm | 3 | Unbounded EOCD/constructor CPU and allocations; the call happens before objcpm caps |
| Reaches constructor but no impact in objcpm's single-reader flow | 3 | Reader/fallback differential or invalid-archive errors; objcpm does not inspect with one reader and extract with another; no reproduced panic |
| Affected by version but requires extraction APIs/features not used by objcpm | 32 | Custom extractor avoids `extract()`, `ZipStreamReader`, permissions, links and output APIs; disabled AES/legacy features; Windows-only paths; unused writer/query methods |

The remaining 12 of the 50 repository advisories do not cover 6.0.0 by version
or were already fixed before it (for example, GHSA-94vh-gphv-8pm8 was fixed in
2.3.0).

The 32 non-reachable version-applicable advisories include path traversal, symlink escape, SUID
preservation, chmod-through-symlink, AES authentication bypass, legacy-codec
allocation/recursion, stream parser differentials, Windows ADS/SMB paths, and
`ZipArchive::extract` TOCTOU issues. They are real upstream bugs, but this code
does not call the affected APIs and disables the affected optional features.

The custom extractor's protections were reviewed as part of that conclusion:
`enclosed_name()` plus the all-`Normal` component check, `take(4097)` for
symlink targets, symlink targets required to be relative with no parent
components, links created only after regular files, `File::create_new` (no
overwrite), and exact `0755`/default modes rather than preserving mode bits.
`ZipArchive::new()` is still in the vulnerable constructor, which is why the
three constructor advisories remain reachable.

### 4.3 Advisory references

- GHSA-w972-8m6f-772m: <https://github.com/zip-rs/zip2/security/advisories/GHSA-w972-8m6f-772m>
- GHSA-x2cq-c87r-5mfx: <https://github.com/zip-rs/zip2/security/advisories/GHSA-x2cq-c87r-5mfx>
- GHSA-2vxq-ffpp-66cq: <https://github.com/zip-rs/zip2/security/advisories/GHSA-2vxq-ffpp-66cq>
- Repository advisory API: <https://api.github.com/repos/zip-rs/zip2/security-advisories>
- OSV query API: <https://api.osv.dev/v1/querybatch>

## 5. Reviewed controls and non-findings

These controls held up under review. They are not vulnerability findings, but
they are relevant evidence for the overall risk assessment.

| Area | Result |
|---|---|
| Command construction | No shell invocation of package data. Git arguments are arrays; URL schemes/hosts are fixed; tag/branch/commit validation rejects option syntax and git-revision metacharacters. |
| Git import | Strips all inherited `GIT_*` variables, isolates `HOME`, disables system/global Git config, hooks, terminal prompts, HTTP redirects and non-HTTPS protocols; uses a bare temporary repository and never checks out files. |
| Git object selection | `ls-tree` accepts only regular `blob` entries; submodules, symlinks and non-regular modes are rejected. `cat-file` is passed a validated 40-hex commit and validated literal path. |
| Source path confinement | Manifest IDs, paths, refs, platforms, names and library names use restrictive ASCII allowlists; package names and paths are checked case-insensitively for collisions. |
| Lock integrity | Manifest digest covers the typed manifest; package hash covers sorted path + length-prefixed file bytes for manifest, license, headers and sources; comparison covers names, commits, hashes and dependency maps; moved tags and altered cache contents are detected. |
| Archive confinement | Rejects absolute paths and `..` components; regular files only for tar; tar links/special files rejected; zip symlinks are validated/deferred; no file overwrite (`create_new`); expanded-size and entry-count caps exist. |
| CMake/Swift generation | Metadata is allowlist-constrained before insertion; names cannot contain quotes, semicolons, `$`, whitespace, or control characters. No package-supplied CMake or shell hooks are executed during resolution. |
| Binary download | HTTPS only, HTTPS-only redirects, fixed curl path/pathname arguments, redirect/time/size limits, SHA-256 verification before extraction; cache hits are re-hashed. |
| Cache integrity | Source cache entries are re-hashed and compared to the lock pin on reuse; asset cache entries are hashed before use. |
| Unsafe code | No `unsafe` blocks or FFI in objcpm's own Rust source. |
| Zip feature surface | `default-features = false`; only `deflate-flate2-zlib-rs` enabled, excluding AES and legacy codecs. |
| Existing tests | Unit tests for path and reference validation; source test covers lock mismatch, tag movement, cache tampering, conflict, cycle, interrupted publish; binary test covers SHA mismatch and a real XCFramework import. |

### 5.1 Deliberate limitations (not counted as findings)

- Any package's source or binary is arbitrary code once the consuming app is
  built/run. objcpm does not sandbox a compiler, linker, or final application.
  Treat adding a dependency as granting it code-execution trust.
- Tags and commits are not cryptographically signed or checked against a
  maintainer identity. The first pin is trust-on-first-use for a given
  repository. Git commit/tag signatures, an allowlist of maintainer keys, or a
  registry with provenance would be new design features.
- The content hash in a reviewed recipe is the binary trust anchor. A valid
  XCFramework code signature is not a substitute for reviewing that recipe.
- System tools (`git`, `curl`, `codesign`, `plutil`, `cmake`, compilers) are
  trusted; updating them is part of the host security baseline.
- A local user with write access to the project or cache can alter accepted
  input or race checks. Worktrees and `OBJCPM_CACHE` should be user-private.
- The lockfile itself is trusted source in the standard package-manager model;
  see OBJCPM-2026-09 for the precise limits of `--locked`.

## 6. Recommendations in execution order

1. **Before relying on `objcpm install --locked` for review:** implement
   OBJCPM-2026-01. Move journal state out of untrusted checkout content and add
   a test for a committed `.objcpm-previous` directory.
2. **Before the next release:** upgrade `zip` to 9.10.1, update lock/tests, and
   gate dependency advisories against both OSV and the repository feed.
3. **Next hardening pass:** use a single validated, bounded, escaped rendering
   path for `tree` and validation errors (OBJCPM-2026-03); add actual Git and
   aggregate install budgets (OBJCPM-2026-04/05).
4. **Before distributing binaries:** decide/enforce signer trust
   (OBJCPM-2026-06), sign/notarize artifacts and publish verification material
   (OBJCPM-2026-08).
5. **Ongoing quality:** reject duplicate JSON map keys (OBJCPM-2026-07), cap
   manifest/lock inputs and names, add regression tests for all reported
   cases, and fuzz the archive and lock parsers with bounded time/memory.
6. **Documentation:** state the trust model, the difference between content
   integrity and publisher authenticity, and the fact that `--locked` is a
   consistency check.

## 7. Audit evidence and verification

### 7.1 Commands run

| Check | Result |
|---|---|
| `cargo fmt --check` | Pass |
| `cargo clippy --locked --all-targets -- -D warnings` | Pass |
| `cargo test --locked --all-targets` | Pass — 4 unit tests |
| `cargo build --locked`; `cargo build --release --locked` | Pass |
| `bash tests/source.sh target/debug/objcpm` | Pass (exit 0); includes local Git fixture, altered lock, tag move, cache tamper and interrupted-install recovery tests |
| `bash tests/binary.sh target/debug/objcpm` | Pass (exit 0, network); imports AgentGraph XCFramework, compiles a consumer, then rejects a changed asset checksum |
| `tests/ios.sh`, `tests/serverkit.sh`, Xcode consumer suite | Not run — require iOS simulator runtime/ServerKit SDK/Xcode test setup beyond this audit's host test |
| OSV `querybatch`, 67 locked crates | 1 package (`zip` 6.0.0), 11 records / 7 distinct advisories |
| GitHub zip2 repository advisory list | 50 records; 38 range-cover 6.0.0; 3 construction/cpu DoS reachable through objcpm |
| Targeted reproductions | Recovery journal, tree terminal/depth, Git lazy fetch, zip constructor timing, ad-hoc `codesign` verification, duplicate JSON key acceptance |

### 7.2 Observed proof summary

| Probe | Observed result |
|---|---|
| Clean visible manifest vs. planted backup | `install --locked --offline` exit 0; hidden `github.com/example/a` dependency installed; backup consumed |
| OSC 8 bytes in lock commit through `tree` | Raw ESC/OSC bytes present in stdout |
| ESC in invalid manifest dependency ID through `check` | Raw ESC bytes present in stderr |
| Deep synthetic lock | Debug 15,000 levels → stack-overflow abort; release 100,000 levels → stack-overflow abort (exit 134) |
| 24 MiB incompressible blob through Git filter | Filtered fetch ≈28 KiB; `cat-file -s` grew the bare store to ≈24,624 KiB before size check |
| `zip` 6.0.0 constructor harness | 81,620 bytes → 5.260 s in release on M3; grows quadratically |
| Ad-hoc-signed minimal framework | `codesign --verify --deep --strict` exit 0; `Signature=adhoc`, no Team ID |
| Duplicate dependency map key | `objcpm check` exit 0, last value retained |

All proof inputs were created in `/tmp` or `target/` and were not committed. The
audited source tree was not modified.

## Appendix A — `zip` 6.0.0 advisory triage

All IDs below are from the upstream repository
`https://github.com/zip-rs/zip2/security/advisories/<ID>`. The list totals the
38 repository records whose version ranges cover 6.0.0. Three records have
incomplete package metadata in the API (`GHSA-fhpg-cf23-mrpv`,
`GHSA-w2w4-j3wm-rrpp` and, in a different range, `GHSA-fpwh-q2m5-vfm2`) and were
evaluated by their stated range/subject; only those covering 6.0.0 are in this
table.

| Disposition | Count | GHSA IDs |
|---|---:|---|
| **Reachable:** constructor CPU/algorithmic complexity | 3 | `GHSA-w972-8m6f-772m`, `GHSA-x2cq-c87r-5mfx`, `GHSA-2vxq-ffpp-66cq` |
| Constructor/parser error or reader differential, no demonstrated objcpm impact | 3 | `GHSA-wjr6-mhvj-cjvm`, `GHSA-2fwm-pm8w-697g`, `GHSA-w2w4-j3wm-rrpp` |
| Extraction/output API only — objcpm uses its own extractor and does not call `ZipArchive::extract`/`create_outfile` | 8 | `GHSA-vv5m-jxxh-4627`, `GHSA-4v9h-p7m9-rh26`, `GHSA-4684-h2q9-2vcp`, `GHSA-q7v9-x93c-xqv3`, `GHSA-9gvv-6cg2-w8vv`, `GHSA-gfq6-89vx-q4j7`, `GHSA-h3x5-6x3j-3qm9`, `GHSA-9657-5g7m-q4pf` |
| AES/ZipCrypto-only — encryption features disabled, no password APIs called | 6 | `GHSA-8hxf-qr8p-62x4`, `GHSA-c9rm-qm35-rhqf`, `GHSA-v59p-pxfc-8xvf`, `GHSA-4963-ggxm-v64x`, `GHSA-cm63-4mhh-887h`, `GHSA-96h7-q4w5-j25w` |
| Legacy `legacy-zip` codecs — feature not enabled | 5 | `GHSA-9hj8-73fh-9963`, `GHSA-9fw6-6jvx-cj63`, `GHSA-66qv-gmq4-qcqj`, `GHSA-rjqv-f2vc-frxh`, `GHSA-p7m8-p9m4-xg4c` |
| Windows-only extraction/path/stream issues — supported hosts are macOS/Linux and code imports Unix symlink APIs | 4 | `GHSA-5qh5-c9fp-66jm`, `GHSA-7r34-rm5p-4wjv`, `GHSA-2qf6-h4q7-hxf8`, `GHSA-2582-27w5-xw4j` |
| Stream/strict-header APIs not used (`ZipStreamReader`, header-consistency validation) | 5 | `GHSA-m665-v7pm-7grj`, `GHSA-gmfj-vffv-32pw`, `GHSA-v5q5-f6gq-jfp6`, `GHSA-xf64-xmq3-82hg`, `GHSA-h5xf-qc2v-94w6` |
| Unused methods only (`has_overlapping_files`, `by_index_seek`, ZipWriter) | 4 | `GHSA-8p9w-4prr-vvqh`, `GHSA-6pf3-pgfg-wg27`, `GHSA-f6gf-fx5m-vx4x`, `GHSA-fhpg-cf23-mrpv` |

The three constructor/parser rows were inspected but not promoted to findings:
they either need a second reader/extractor (not present here) or result in
`InvalidArchive` errors rather than a confinement or integrity bypass. The
`GHSA-w2w4-j3wm-rrpp` underflow claim did not reproduce as a panic on 6.0.0;
the relevant lower-bound check exists at `spec.rs:713` in the crate. No
conclusion of a code-execution path depends on those records.

## Appendix B — Reproduction notes

1. **Recovery journal:** Create a clean app and its matching lock. Generate a
   valid hidden manifest/lock pair in a second fixture, then place those files
   plus `pending` and `.objcpm.absent` under `.objcpm-previous/`. Run
   `objcpm install --locked --offline`. Observed exit 0 and hidden dependency
   installed. This only needs a prepopulated cache when offline; online fetching
   uses the normal resolver.
2. **Tree depth/bytes:** A lock is ordinary JSON; set `manifest_sha256` to the
   typed root manifest's SHA-256 as the program does, then put arbitrary strings
   in `packages[id].commit` or `packages[id].dependencies` keys. A synthetic
   package chain (root ID must pass `valid_id`; child map keys are not validated
   by `tree`) demonstrates the recursive path.
3. **Git lazy fetch:** Use a local bare repo with `uploadpack.allowFilter=true`,
   fetch with the same filter and depth settings, then run
   `git cat-file -s <commit>:<path>` on an omitted random blob. Measure the
   object store before and after.
4. **Zip constructor:** Create a temporary Cargo project with
   `zip = { version = "=6.0.0", default-features = false,
   features = ["deflate-flate2-zlib-rs"] }`, emit the overlapping ZIP64 EOCD
   structure from the upstream GHSA-w972 description, and time
   `ZipArchive::new(Cursor::new(&bytes))`. Results are in §3/OBJCPM-2026-02.
5. **Ad-hoc code signature:** Make a minimal `.framework` with `Info.plist` and
   a compiled library, sign it with `codesign --force --sign -`, then run
   `/usr/bin/codesign --verify --deep --strict`. It returns 0 and reports the
   ad-hoc signature with no Team ID.

## Appendix C — Deliverable status

- Audit artifacts: this report and [`security_log.md`](security_log.md).
- Source code changes: none.
- Findings are based on the 2026-12-28 v0.5.0 revision and advisory feeds current
  at that date. Re-run the advisory checks after remediating the zip dependency.
- Next review trigger: after repairing OBJCPM-2026-01 and OBJCPM-2026-02, or
  before any later public binary release.
