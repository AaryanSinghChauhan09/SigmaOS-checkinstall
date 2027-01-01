// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::process::Command;

#[test]
fn cli_version_help_and_dry_run_build_deb_json() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_checkinstall");
    let root = std::env::temp_dir().join(format!("ci-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("usr/bin")).unwrap();
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::write(root.join("usr/bin/hello"), "#!/bin/sh\necho hi\n").unwrap();
    fs::write(root.join("etc/hello.conf"), "key=val\n").unwrap();
    let deb_out = root.join("hello.deb");

    // Act
    let ver = Command::new(bin)
        .arg("--version")
        .output()
        .expect("version");
    let dry = Command::new(bin)
        .args([
            &format!("--root={}", root.display()),
            "--pkgname=hello",
            "--pkgversion=1.0-1",
            &format!("--output={}", deb_out.display()),
            "--dry-run",
            "--json",
            "build-deb",
        ])
        .output()
        .expect("dry-run");
    let bad = Command::new(bin)
        .arg("control")
        .output()
        .expect("missing root");

    // Assert
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("checkinstall"));
    assert!(dry.status.success());
    let dry_out = String::from_utf8_lossy(&dry.stdout);
    assert!(dry_out.contains("\"dry_run\":true"));
    assert!(dry_out.contains("\"conffiles\":1"));
    assert!(!deb_out.exists());
    assert_eq!(bad.status.code(), Some(2));
    let _ = fs::remove_dir_all(&root);
}
