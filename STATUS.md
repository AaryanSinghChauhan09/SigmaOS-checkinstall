# SigmaOS-checkinstall — Current Working & Connection Status

## Component

- **Name:** SigmaOS-checkinstall
- **Description:** checkinstall(8)-compatible install-manifest to .deb/dpkg-record generator
- **Manifest:** `COMPONENT.toml`
- **Agent rules:** `AGENTS.md`

## Working status

- Implementation: Rust crate (`src/lib.rs` + `src/main.rs`), real working code — no stubs.
- Verification gates: `cargo build`, `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`.
- Tests: AAA-pattern integration tests under `tests/`; where the component mirrors a standard Unix tool, output is verified byte-identical against the reference implementation.

## Contract

- Provides:  `checkinstall`, `sigmaos-checkinstall`
- Depends on:  
- Interconnect hook: `tools-sigmaos.sh`

## Connection status

- Part of the SigmaOS multi-repository component ecosystem; single `main` branch per repository.
- Cross-component wiring is declared in `COMPONENT.toml` ([contract] provides/depends_on) and exercised through `tools-sigmaos.sh`.
- Gaps and next milestones are tracked in `COMPONENT.toml` ([maturity]) and the project wiki.

## AI agent rules for future development

See `AGENTS.md` — it is the authoritative rule set (build/test gates, no-unsafe, AAA tests,
GPL-3.0-or-later, SigmaOS identity, no upstream references, fail-fast, secure defaults).

### Debian-Track Readiness (Debian/Mint-style stability)

1. **Native fit** — this component generates `.deb`/dpkg records, so it
   is a first-class citizen of the `trixie-sigmaos` suite; validate
   generated packages with `dpkg-deb --info`/`lintian` before publish.
2. **Signed publish** — packages it produces still enter the suite via
   `SigmaOS-pkgs-deb` with maintainer signing (`SIGMAOS_DEB_SIGN_KEY`).

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Implemented`
- **Next milestone:** maintainer-script generation, --fstrans backup mode, install interception
- **Test evidence:** 8 unit tests; cargo test green
- Declared next milestone: maintainer-script generation, --fstrans backup mode, install interception
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
