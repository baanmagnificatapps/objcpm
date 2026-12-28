# Security report feed

Most recent report first. Each entry is a short summary; open the linked report
for scope, metadata, evidence, and remediation.

## 2026-12-28 — objcpm 0.5.0 — OBJCPM-SA-2026-12-28-01

**Status:** Final · **Overall risk:** Medium · **Audit model:** `deepseek-flash` (reasoning effort `max`)
**Target:** `v0.5.0` at `c8ad0dd5f0cc0c40fa17d30b4e03a034e7398078`
**Report:** [objcpm-security-audit-2026-12-28.md](objcpm-security-audit-2026-12-28.md)

**Findings:** 0 Critical · 0 High · **2 Medium** · 3 Low · 4 Informational

- **Medium — Recovery journal bypass.** A committed `.objcpm-previous/` can
  replace the reviewed manifest and lock before `--locked` is checked. A clean
  visible manifest was silently replaced with a hidden dependency while
  `objcpm install --locked --offline` exited 0. Fix before relying on locked
  fresh checkouts for review.
- **Medium — Zip constructor CPU DoS.** Locked `zip` 6.0.0 has reachable
  construction-time complexity bugs. An 81.6 KB crafted archive took 5.26 s to
  reject on the audit M3; upstream reports 400 KB taking about four minutes.
  Upgrade to 9.10.1 and gate on upstream repository advisories, not OSV alone.
- **Low — Unescaped/unbounded `tree` output.** Raw terminal escape sequences
  and a stack-overflow abort were reproduced; validation diagnostics also
  interpolate untrusted fields.
- **Low — Resource-limit gaps.** Git's lazy fetch defeats the blob-size filter,
  and per-package caps permit large aggregate installs.
- **Informational:** no trusted XCFramework signer anchor; duplicate JSON map
  keys; unsigned release packaging; `--locked` is consistency only.

**Priority actions:** move recovery state outside the checked-out tree; upgrade
`zip` to 9.10.1; validate/escape all untrusted output; add real Git and
aggregate install budgets; sign distribution artifacts and document the trust
model.
