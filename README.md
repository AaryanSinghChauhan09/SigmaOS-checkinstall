# SigmaOS-checkinstall

`checkinstall`-compatible tool that turns a staging-root install tree
into either a real `.deb` package or dpkg database records
(`status` stanza, `.list`, `.md5sums`, `conffiles`).

Category: system
Kind: command
Language: Rust

## Usage

```sh
checkinstall --root ./pkgroot --pkgname mypkg --pkgversion 1.0-1 build-deb
checkinstall --root ./pkgroot --pkgname mypkg status
checkinstall --root ./pkgroot --pkgname mypkg md5sums
```

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
