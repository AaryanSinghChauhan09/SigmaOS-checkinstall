// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! checkinstall — turn a staging-root install into a .deb or dpkg record.

use std::collections::BTreeSet;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use sigmaos_checkinstall::{
    build_deb, conffile_set, control_stanza, list_text, md5sums_text, scan, status_stanza, PkgMeta,
};

const USAGE: &str = "usage: checkinstall [options] --root DIR <command>\n\
\x20  build-deb        assemble <name>_<version>_<arch>.deb (default out)\n\
\x20  control          print the control stanza\n\
\x20  status           print the dpkg status stanza\n\
\x20  list             print the .list file content\n\
\x20  md5sums          print the .md5sums file content\n\
\x20options:\n\
\x20      --root=DIR        staging directory to scan (required)\n\
\x20      --pkgname=NAME    package name (default: dir basename)\n\
\x20      --pkgversion=VER  package version (default: 1.0-1)\n\
\x20      --arch=ARCH       architecture (default: all)\n\
\x20      --maintainer=STR  maintainer field\n\
\x20      --description=STR description synopsis\n\
\x20      --section=SEC     section (default: utils)\n\
\x20      --conffile=PATH   extra conffile (repeatable)\n\
\x20      --no-auto-conffiles  disable /etc conffile detection\n\
\x20      --output=FILE     .deb output path (default ./<name>_<ver>_<arch>.deb)\n\
\x20      --dry-run         plan build-deb without writing .deb\n\
\x20      --json            machine-readable output\n\
\x20  -h, --help            this help\n\
\x20  -V, --version         print version\n";

fn json_escape(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn main() -> ExitCode {
    let mut root: Option<PathBuf> = None;
    let mut meta = PkgMeta::new("", "1.0-1");
    let mut meta_set = false;
    let mut extra_conffiles: Vec<String> = Vec::new();
    let mut auto_conffiles = true;
    let mut output: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut json = false;
    let mut positional: Vec<String> = Vec::new();

    for arg in env::args().skip(1) {
        if arg == "-h" || arg == "--help" {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        } else if arg == "-V" || arg == "--version" {
            println!("checkinstall {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        } else if arg == "--dry-run" {
            dry_run = true;
        } else if arg == "--json" {
            json = true;
        } else if let Some(v) = arg.strip_prefix("--root=") {
            root = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--pkgname=") {
            meta.name = v.to_string();
            meta_set = true;
        } else if let Some(v) = arg.strip_prefix("--pkgversion=") {
            meta.version = v.to_string();
            meta_set = true;
        } else if let Some(v) = arg.strip_prefix("--arch=") {
            meta.architecture = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--maintainer=") {
            meta.maintainer = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--description=") {
            meta.description = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--section=") {
            meta.section = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--conffile=") {
            extra_conffiles.push(v.to_string());
        } else if arg == "--no-auto-conffiles" {
            auto_conffiles = false;
        } else if let Some(v) = arg.strip_prefix("--output=") {
            output = Some(PathBuf::from(v));
        } else if arg.starts_with('-') {
            eprintln!("checkinstall: unknown option {arg}");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        } else {
            positional.push(arg);
        }
    }
    let _ = meta_set;

    let Some(root) = root else {
        eprintln!("checkinstall: --root is required");
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let Some(cmd) = positional.first().map(|s| s.as_str()) else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };

    if meta.name.is_empty() {
        meta.name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "local".to_string());
    }

    let manifest = match scan(&root) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("checkinstall: {e}");
            return ExitCode::FAILURE;
        }
    };
    let conffiles: BTreeSet<String> = conffile_set(&manifest, &extra_conffiles, auto_conffiles);

    match cmd {
        "control" => match control_stanza(&meta, &manifest) {
            Ok(s) => {
                print!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("checkinstall: {e}");
                ExitCode::FAILURE
            }
        },
        "status" => match status_stanza(&meta, &manifest, &conffiles) {
            Ok(s) => {
                print!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("checkinstall: {e}");
                ExitCode::FAILURE
            }
        },
        "list" => {
            print!("{}", list_text(&manifest));
            ExitCode::SUCCESS
        }
        "md5sums" => {
            print!("{}", md5sums_text(&manifest));
            ExitCode::SUCCESS
        }
        "build-deb" => {
            let out = output.unwrap_or_else(|| {
                PathBuf::from(format!(
                    "{}_{}_{}.deb",
                    meta.name, meta.version, meta.architecture
                ))
            });
            if dry_run {
                if json {
                    println!(
                        "{{\"dry_run\":true,\"output\":{},\"name\":{},\"version\":{},\"arch\":{},\"conffiles\":{}}}",
                        json_escape(&out.display().to_string()),
                        json_escape(&meta.name),
                        json_escape(&meta.version),
                        json_escape(&meta.architecture),
                        conffiles.len()
                    );
                } else {
                    println!("[dry-run] would build {}", out.display());
                }
                return ExitCode::SUCCESS;
            }
            match build_deb(&meta, &manifest, &conffiles, &out) {
                Ok(()) => {
                    if json {
                        println!(
                            "{{\"dry_run\":false,\"output\":{},\"name\":{},\"version\":{},\"arch\":{}}}",
                            json_escape(&out.display().to_string()),
                            json_escape(&meta.name),
                            json_escape(&meta.version),
                            json_escape(&meta.architecture)
                        );
                    } else {
                        println!("{}", out.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("checkinstall: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("checkinstall: unknown command {cmd:?}");
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
