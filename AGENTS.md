# AGENTS.md — SigmaOS-checkinstall

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `checkinstall`-compatible staging-root scanner → package artifacts:
  `Manifest`/`FileEntry` (path/mode/size/md5, symlink-safe walk),
  `PkgMeta` control fields, `Installed-Size` KiB, `/etc/` conffile
  autodetect + explicit `--conffile`, `control`/`status`/`list`/
  `md5sums`/`conffiles` text renderers, and `build_deb` assembling a
  real `.deb` ar archive (`debian-binary` + `control.tar.gz` +
  `data.tar.gz` via tar+flate2).

## Repository Skill

- Read `.agents/skills/sigmaos-checkinstall-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
