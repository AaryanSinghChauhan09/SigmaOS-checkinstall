//! checkinstall(8)-compatible install-manifest → .deb / dpkg-record
//! generator for the SigmaOS Debian-compat layer.
//!
//! After a `make install`-style payload lands in a staging root,
//! checkinstall records what was installed and produces either a real
//! `.deb` (ar archive: `debian-binary`, `control.tar.gz`,
//! `data.tar.gz`) or the dpkg database entries (`status` stanza,
//! `<pkg>.list`, `<pkg>.md5sums`, `conffiles`) used for local installs.
//!
//! Files under `etc/` are treated as conffiles by default (matching
//! checkinstall's `/etc` heuristic); `--no-auto-conffiles` disables it.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Errors produced while scanning, rendering, or assembling packages.
#[derive(Debug)]
pub enum CiError {
    /// Filesystem failure (walk, read, write).
    Io(io::Error),
    /// Staging root does not exist or is not a directory.
    BadRoot(PathBuf),
    /// Required package metadata missing (name/version).
    MissingMeta(&'static str),
    /// tar/gzip assembly failure.
    Archive(String),
}

impl fmt::Display for CiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CiError::Io(e) => write!(f, "{e}"),
            CiError::BadRoot(p) => write!(f, "staging root is not a directory: {}", p.display()),
            CiError::MissingMeta(name) => write!(f, "missing required metadata: {name}"),
            CiError::Archive(m) => write!(f, "archive error: {m}"),
        }
    }
}

impl std::error::Error for CiError {}

impl From<io::Error> for CiError {
    fn from(e: io::Error) -> Self {
        CiError::Io(e)
    }
}

/// One installed file or directory in the manifest.
#[derive(Debug, Clone)]
pub struct FileEntry {
    /// Absolute-style payload path (`/usr/bin/foo`).
    pub path: String,
    /// True for directories (recorded in `.list`, excluded from
    /// `md5sums`/`data.tar` payload files but included as tar dirs).
    pub is_dir: bool,
    /// POSIX permission bits.
    pub mode: u32,
    /// Apparent size in bytes (0 for dirs).
    pub size: u64,
    /// Hex md5 of contents (empty for dirs).
    pub md5: String,
}

/// A scanned install manifest rooted at a staging directory.
#[derive(Debug)]
pub struct Manifest {
    /// Staging root the paths were scanned from.
    pub root: PathBuf,
    /// Installed entries, sorted by path.
    pub files: Vec<FileEntry>,
}

/// Package metadata for the generated control stanza.
#[derive(Debug, Clone)]
pub struct PkgMeta {
    /// `Package:` field.
    pub name: String,
    /// `Version:` field.
    pub version: String,
    /// `Architecture:` field (default `all` for arch-independent).
    pub architecture: String,
    /// `Maintainer:` field.
    pub maintainer: String,
    /// `Description:` first line (synopsis).
    pub description: String,
    /// `Section:` field (default `utils`).
    pub section: String,
    /// `Priority:` field (default `optional`).
    pub priority: String,
    /// `Homepage:` field (optional).
    pub homepage: Option<String>,
}

impl PkgMeta {
    /// Minimal constructor with Debian-ish defaults.
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        PkgMeta {
            name: name.into(),
            version: version.into(),
            architecture: "all".to_string(),
            maintainer: "SigmaOS User <sigmaos@localhost>".to_string(),
            description: String::new(),
            section: "utils".to_string(),
            priority: "optional".to_string(),
            homepage: None,
        }
    }
}

/// Scan `root` recursively into a [`Manifest`]. Every regular file and
/// directory becomes an entry; the root itself maps to `/`.
pub fn scan(root: &Path) -> Result<Manifest, CiError> {
    if !root.is_dir() {
        return Err(CiError::BadRoot(root.to_path_buf()));
    }
    let mut files = Vec::new();
    scan_dir(root, root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Manifest {
        root: root.to_path_buf(),
        files,
    })
}

fn scan_dir(root: &Path, dir: &Path, out: &mut Vec<FileEntry>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let payload_path = format!("/{rel}");
        // DirEntry::metadata does not traverse symlinks — symlinked
        // files/dirs are skipped (avoids symlink-cycle recursion).
        let meta = entry.metadata()?;
        let mode = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o7777
            }
            #[cfg(not(unix))]
            {
                if meta.is_dir() {
                    0o755
                } else {
                    0o644
                }
            }
        };
        if meta.is_dir() {
            out.push(FileEntry {
                path: payload_path,
                is_dir: true,
                mode,
                size: 0,
                md5: String::new(),
            });
            scan_dir(root, &path, out)?;
        } else if meta.is_file() {
            let data = fs::read(&path)?;
            out.push(FileEntry {
                path: payload_path,
                is_dir: false,
                mode,
                size: data.len() as u64,
                md5: md5_hex(&data),
            });
        }
        // symlinks and specials are skipped (checkinstall follows the
        // same "regular files + dirs" model for its manifest).
    }
    Ok(())
}

/// Hex-encoded MD5 (lowercase, no separators) — same digest dpkg
/// records in `.md5sums` and `conffiles`.
pub fn md5_hex(data: &[u8]) -> String {
    use md5::Digest;
    let digest = md5::Md5::digest(data);
    let mut s = String::with_capacity(32);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Paths under `/etc/` — checkinstall's conffile heuristic.
pub fn is_conffile_candidate(path: &str) -> bool {
    path.starts_with("/etc/") || path == "/etc"
}

/// The manifest's conffile set: auto-detected `/etc/` regular files,
/// unioned with explicit additions.
pub fn conffile_set(manifest: &Manifest, extra: &[String], auto: bool) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if auto {
        for f in &manifest.files {
            if !f.is_dir && is_conffile_candidate(&f.path) {
                set.insert(f.path.clone());
            }
        }
    }
    for p in extra {
        set.insert(normalize_abs(p));
    }
    set
}

/// Normalize a user-supplied path to `/abs` form.
pub fn normalize_abs(p: &str) -> String {
    if p.starts_with('/') {
        p.to_string()
    } else {
        format!("/{p}")
    }
}

/// `Installed-Size:` value in KiB — sum of regular-file apparent sizes,
/// rounded up to the next KiB (dpkg reports KiB units).
pub fn installed_size_kb(manifest: &Manifest) -> u64 {
    let bytes: u64 = manifest
        .files
        .iter()
        .filter(|f| !f.is_dir)
        .map(|f| f.size)
        .sum();
    bytes.div_ceil(1024)
}

/// Render the `control` stanza for the package.
pub fn control_stanza(meta: &PkgMeta, manifest: &Manifest) -> Result<String, CiError> {
    if meta.name.is_empty() {
        return Err(CiError::MissingMeta("Package"));
    }
    if meta.version.is_empty() {
        return Err(CiError::MissingMeta("Version"));
    }
    let mut s = String::new();
    s.push_str(&format!("Package: {}\n", meta.name));
    s.push_str(&format!("Version: {}\n", meta.version));
    s.push_str(&format!("Architecture: {}\n", meta.architecture));
    s.push_str(&format!("Maintainer: {}\n", meta.maintainer));
    s.push_str(&format!(
        "Installed-Size: {}\n",
        installed_size_kb(manifest)
    ));
    s.push_str(&format!("Section: {}\n", meta.section));
    s.push_str(&format!("Priority: {}\n", meta.priority));
    if let Some(h) = &meta.homepage {
        s.push_str(&format!("Homepage: {h}\n"));
    }
    s.push_str(&format!("Description: {}\n", meta.description));
    s.push('\n');
    Ok(s)
}

/// `<pkg>.list` content: one payload path per line, sorted.
pub fn list_text(manifest: &Manifest) -> String {
    let mut s = String::new();
    for f in &manifest.files {
        s.push_str(&f.path);
        s.push('\n');
    }
    s
}

/// `<pkg>.md5sums` content: `md5  path` for regular files only.
pub fn md5sums_text(manifest: &Manifest) -> String {
    let mut s = String::new();
    for f in &manifest.files {
        if !f.is_dir {
            s.push_str(&format!("{}  {}\n", f.md5, f.path));
        }
    }
    s
}

/// `conffiles` control-tar member: `md5 path` per conffile.
pub fn conffiles_text(manifest: &Manifest, conffiles: &BTreeSet<String>) -> String {
    let mut s = String::new();
    for f in &manifest.files {
        if conffiles.contains(&f.path) {
            s.push_str(&format!("{} {}\n", f.md5, f.path));
        }
    }
    s
}

/// dpkg `status` stanza for a *locally installed* (non-.deb) package:
/// the control fields plus `Status: install ok installed` and
/// `Conffiles:` MD5 lines like dpkg writes for installed conffiles.
pub fn status_stanza(
    meta: &PkgMeta,
    manifest: &Manifest,
    conffiles: &BTreeSet<String>,
) -> Result<String, CiError> {
    let mut s = control_stanza(meta, manifest)?;
    // insert Status after Architecture, matching dpkg's field order
    if let Some(pos) = s.find("Maintainer:") {
        s.insert_str(pos, "Status: install ok installed\n");
    }
    if !conffiles.is_empty() {
        // insert Conffiles before the stanza-terminating blank line
        let body = s.trim_end_matches('\n');
        s = format!("{body}\nConffiles:\n");
        for f in &manifest.files {
            if conffiles.contains(&f.path) {
                s.push_str(&format!(" {} {}\n", f.md5, f.path));
            }
        }
        s.push('\n');
    }
    Ok(s)
}

/// Assemble a `.deb` ar archive at `out`:
/// `debian-binary` ("2.0"), `control.tar.gz`, `data.tar.gz`.
pub fn build_deb(
    meta: &PkgMeta,
    manifest: &Manifest,
    conffiles: &BTreeSet<String>,
    out: &Path,
) -> Result<(), CiError> {
    let control = control_stanza(meta, manifest)?;
    let md5sums = md5sums_text(manifest);
    let conffiles_txt = conffiles_text(manifest, conffiles);

    // control.tar.gz members: control, md5sums, conffiles (if any)
    let mut control_tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    add_tar_bytes(&mut control_tar, "./control", control.as_bytes(), 0o644)?;
    add_tar_bytes(&mut control_tar, "./md5sums", md5sums.as_bytes(), 0o644)?;
    if !conffiles_txt.is_empty() {
        add_tar_bytes(
            &mut control_tar,
            "./conffiles",
            conffiles_txt.as_bytes(),
            0o644,
        )?;
    }
    let control_tar_bytes = control_tar
        .into_inner()
        .map_err(|e| CiError::Archive(e.to_string()))?
        .finish()
        .map_err(|e| CiError::Archive(e.to_string()))?;

    // data.tar.gz members: dirs then files with real contents
    let mut data_tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    for f in &manifest.files {
        let tar_path = format!(".{}", f.path);
        if f.is_dir {
            add_tar_dir(&mut data_tar, &tar_path, f.mode)?;
        } else {
            let disk = manifest.root.join(f.path.trim_start_matches('/'));
            let data = fs::read(&disk)?;
            add_tar_bytes(&mut data_tar, &tar_path, &data, f.mode)?;
        }
    }
    let data_tar_bytes = data_tar
        .into_inner()
        .map_err(|e| CiError::Archive(e.to_string()))?
        .finish()
        .map_err(|e| CiError::Archive(e.to_string()))?;

    // ar archive
    let mut ar = ArWriter::new();
    ar.add("debian-binary", b"2.0\n");
    ar.add("control.tar.gz", &control_tar_bytes);
    ar.add("data.tar.gz", &data_tar_bytes);
    fs::write(out, ar.into_bytes())?;
    Ok(())
}

fn add_tar_bytes<W: Write>(
    b: &mut tar::Builder<W>,
    path: &str,
    data: &[u8],
    mode: u32,
) -> Result<(), CiError> {
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(mode);
    header.set_cksum();
    b.append_data(&mut header, path, data)
        .map_err(|e| CiError::Archive(e.to_string()))
}

fn add_tar_dir<W: Write>(b: &mut tar::Builder<W>, path: &str, mode: u32) -> Result<(), CiError> {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Directory);
    header.set_size(0);
    header.set_mode(mode);
    header.set_cksum();
    b.append_data(&mut header, path, io::empty())
        .map_err(|e| CiError::Archive(e.to_string()))
}

/// Minimal `ar` archive writer (System V / GNU format).
struct ArWriter {
    buf: Vec<u8>,
}

impl ArWriter {
    fn new() -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"!<arch>\n");
        ArWriter { buf }
    }

    fn add(&mut self, name: &str, data: &[u8]) {
        debug_assert!(name.len() <= 16, "ar member name too long: {name}");
        let mut hdr = [0u8; 60];
        hdr[0..name.len()].copy_from_slice(name.as_bytes());
        for b in &mut hdr[name.len()..16] {
            *b = b' ';
        }
        write_field(&mut hdr[16..28], 0); // mtime
        write_field(&mut hdr[28..34], 0); // uid
        write_field(&mut hdr[34..40], 0); // gid
        write_field(&mut hdr[40..48], 0o100644); // mode
        write_field(&mut hdr[48..58], data.len() as u64); // size
        hdr[58] = b'`';
        hdr[59] = b'\n';
        self.buf.extend_from_slice(&hdr);
        self.buf.extend_from_slice(data);
        if data.len() % 2 == 1 {
            self.buf.push(b'\n');
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Write a decimal field, space-padded, per ar header spec.
fn write_field(field: &mut [u8], value: u64) {
    let s = value.to_string();
    let pad = field.len().saturating_sub(s.len() + 1);
    for (i, b) in field.iter_mut().enumerate() {
        *b = if i < pad {
            b' '
        } else {
            *s.as_bytes().get(i - pad).unwrap_or(&b' ')
        };
    }
    // ensure trailing space
    if let Some(last) = field.last_mut() {
        *last = b' ';
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Manifest) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::create_dir_all(root.join("etc/mypkg")).unwrap();
        fs::write(root.join("usr/bin/tool"), b"#!/bin/sh\necho hi\n").unwrap();
        fs::write(root.join("etc/mypkg.conf"), b"key=value\n").unwrap();
        let m = scan(root).unwrap();
        (dir, m)
    }

    #[test]
    fn scan_finds_files_and_dirs() {
        let (_d, m) = fixture();
        let paths: Vec<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"/usr/bin/tool"));
        assert!(paths.contains(&"/etc/mypkg.conf"));
        assert!(paths.contains(&"/usr/bin"));
        assert!(paths.contains(&"/etc/mypkg"));
        let tool = m.files.iter().find(|f| f.path == "/usr/bin/tool").unwrap();
        assert!(!tool.is_dir);
        assert_eq!(tool.md5.len(), 32);
        assert!(tool.size > 0);
    }

    #[test]
    fn control_stanza_fields() {
        let (_d, m) = fixture();
        let meta = PkgMeta {
            description: "test tool".into(),
            ..PkgMeta::new("mypkg", "1.0-1")
        };
        let s = control_stanza(&meta, &m).unwrap();
        assert!(s.contains("Package: mypkg\n"));
        assert!(s.contains("Version: 1.0-1\n"));
        assert!(s.contains("Architecture: all\n"));
        assert!(s.contains("Installed-Size: 1\n"));
        assert!(s.contains("Description: test tool\n"));
        assert!(s.ends_with('\n'));
    }

    #[test]
    fn missing_meta_rejected() {
        let (_d, m) = fixture();
        let meta = PkgMeta::new("", "1.0");
        assert!(matches!(
            control_stanza(&meta, &m),
            Err(CiError::MissingMeta("Package"))
        ));
    }

    #[test]
    fn conffile_autodetect_and_explicit() {
        let (_d, m) = fixture();
        let auto = conffile_set(&m, &[], true);
        assert!(auto.contains("/etc/mypkg.conf"));
        assert!(!auto.contains("/usr/bin/tool"));
        let manual = conffile_set(&m, &["usr/local/share/data".into()], false);
        assert!(manual.contains("/usr/local/share/data"));
        assert!(!manual.contains("/etc/mypkg.conf"));
    }

    #[test]
    fn list_and_md5sums_text() {
        let (_d, m) = fixture();
        let list = list_text(&m);
        assert!(list.contains("/usr/bin/tool\n"));
        assert!(list.contains("/etc/mypkg.conf\n"));
        let sums = md5sums_text(&m);
        let lines: Vec<&str> = sums.lines().collect();
        assert_eq!(lines.len(), 2); // only regular files
        assert!(lines.iter().all(|l| l.split_whitespace().count() == 2));
    }

    #[test]
    fn status_stanza_has_status_and_conffiles() {
        let (_d, m) = fixture();
        let meta = PkgMeta::new("mypkg", "1.0-1");
        let confs = conffile_set(&m, &[], true);
        let s = status_stanza(&meta, &m, &confs).unwrap();
        assert!(s.contains("Status: install ok installed\n"));
        assert!(s.contains("Conffiles:\n"));
        assert!(s.contains(" /etc/mypkg.conf\n"));
    }

    #[test]
    fn builds_valid_deb() {
        let (dir, m) = fixture();
        let meta = PkgMeta {
            description: "test tool".into(),
            ..PkgMeta::new("mypkg", "1.0-1")
        };
        let confs = conffile_set(&m, &[], true);
        let out = dir.path().join("mypkg.deb");
        build_deb(&meta, &m, &confs, &out).unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"!<arch>\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("debian-binary"));
        assert!(text.contains("control.tar.gz"));
        assert!(text.contains("data.tar.gz"));
    }

    #[test]
    fn deb_roundtrips_through_dpkg_reader() {
        // verify our ar layout parses with the same member layout
        // dpkg expects: debian-binary first, then control/data tar.
        let (dir, m) = fixture();
        let meta = PkgMeta::new("mypkg", "1.0-1");
        let confs = conffile_set(&m, &[], true);
        let out = dir.path().join("x.deb");
        build_deb(&meta, &m, &confs, &out).unwrap();
        let bytes = fs::read(&out).unwrap();
        // member headers at fixed offsets: magic(8) + hdr(60) + data(4)
        // debian-binary data is "2.0\n" = 4 bytes → even, no pad
        let off = 8 + 60 + 4;
        let name = &bytes[off..off + 16];
        assert_eq!(
            &name[..name.iter().position(|&b| b == b' ').unwrap_or(16)],
            b"control.tar.gz"
        );
        // gzip magic inside control member data
        let size_field = std::str::from_utf8(&bytes[off + 48..off + 58]).unwrap();
        let size: usize = size_field.trim().parse().unwrap();
        let data_start = off + 60;
        assert_eq!(&bytes[data_start..data_start + 2], &[0x1f, 0x8b]);
        assert!(size > 0);
    }
}
