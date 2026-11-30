// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The files the installer carries: one folder per program and the shared ffmpeg, with a
//! SHA-256 manifest (`manifest.sha256`, the format of `sha256sum`) that is checked before
//! anything is copied. Paths come from the manifest and must stay under the folder.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

/// The manifest file at the root of the payload.
pub const MANIFEST: &str = "manifest.sha256";
/// The folder of the shared ffmpeg, in the payload and in the installation.
pub const FFMPEG: &str = "ffmpeg";
/// Largest manifest read.
const MAX_MANIFEST: u64 = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum PayloadError {
    #[error("the installer's files cannot be read: {0}")]
    Io(#[from] io::Error),
    #[error("the installer's list of files is damaged (line {0})")]
    Manifest(usize),
    #[error("unsafe file name in the installer: {0}")]
    Unsafe(String),
    #[error("the installer is damaged: {0} does not match its checksum")]
    Checksum(String),
    #[error("the installer is damaged: it has no files for {0}")]
    Empty(String),
}

/// True when `path` is relative and made of plain names only (no `..`, no root).
pub fn is_safe(path: &Path) -> bool {
    path.components().next().is_some()
        && path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// The SHA-256 of a file, in lower-case hexadecimal.
pub fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// An opened payload: its folder and the files of its manifest with their checksums.
#[derive(Debug, Clone)]
pub struct Payload {
    pub root: PathBuf,
    files: BTreeMap<PathBuf, String>,
}

impl Payload {
    /// Reads the manifest of the payload at `root`.
    pub fn open(root: &Path) -> Result<Payload, PayloadError> {
        let mut text = String::new();
        File::open(root.join(MANIFEST))?
            .take(MAX_MANIFEST)
            .read_to_string(&mut text)?;
        let mut files = BTreeMap::new();
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.is_empty()) {
            let (hash, name) = line
                .split_once("  ")
                .or_else(|| line.split_once(" *"))
                .filter(|(h, _)| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or(PayloadError::Manifest(n + 1))?;
            let path = PathBuf::from(name.strip_prefix("./").unwrap_or(name));
            if !is_safe(&path) {
                return Err(PayloadError::Unsafe(name.to_string()));
            }
            files.insert(path, hash.to_ascii_lowercase());
        }
        Ok(Payload {
            root: root.to_path_buf(),
            files,
        })
    }

    /// The files of one folder of the payload, as paths relative to the payload.
    pub fn folder(&self, name: &str) -> Result<Vec<PathBuf>, PayloadError> {
        let v: Vec<PathBuf> = self
            .files
            .keys()
            .filter(|p| p.starts_with(name))
            .cloned()
            .collect();
        if v.is_empty() {
            return Err(PayloadError::Empty(name.to_string()));
        }
        Ok(v)
    }

    /// Checks that a file is a plain file with the checksum of the manifest.
    pub fn verify(&self, file: &Path) -> Result<(), PayloadError> {
        let path = self.root.join(file);
        let name = || file.display().to_string();
        if !std::fs::symlink_metadata(&path)?.is_file() {
            return Err(PayloadError::Unsafe(name()));
        }
        match self.files.get(file) {
            Some(want) if *want == sha256(&path)? => Ok(()),
            _ => Err(PayloadError::Checksum(name())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_manifest(root: &Path, text: &str) {
        std::fs::write(root.join(MANIFEST), text).unwrap();
    }

    // covers: REQ-388
    #[test]
    fn the_manifest_is_read_checked_and_kept_inside_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir(root.join("ffmpeg")).unwrap();
        std::fs::write(root.join("ffmpeg/ffmpeg"), "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        write_manifest(root, &format!("{abc}  ./ffmpeg/ffmpeg\n"));
        let p = Payload::open(root).unwrap();
        let files = p.folder("ffmpeg").unwrap();
        assert_eq!(files, [PathBuf::from("ffmpeg/ffmpeg")]);
        p.verify(&files[0]).unwrap();
        assert!(matches!(p.folder("videolore"), Err(PayloadError::Empty(_))));
        assert!(matches!(
            p.verify(Path::new(MANIFEST)),
            Err(PayloadError::Checksum(_))
        ));
        std::fs::write(root.join("ffmpeg/ffmpeg"), "changed").unwrap();
        assert!(matches!(
            p.verify(&files[0]),
            Err(PayloadError::Checksum(_))
        ));
        #[cfg(unix)]
        {
            std::fs::remove_file(root.join("ffmpeg/ffmpeg")).unwrap();
            std::os::unix::fs::symlink("/etc/hostname", root.join("ffmpeg/ffmpeg")).unwrap();
            assert!(matches!(p.verify(&files[0]), Err(PayloadError::Unsafe(_))));
        }
        for bad in ["../x", "/etc/passwd", "a/../../x"] {
            write_manifest(root, &format!("{abc}  {bad}\n"));
            assert!(
                matches!(Payload::open(root), Err(PayloadError::Unsafe(_))),
                "{bad}"
            );
        }
        for bad in ["short  a\n", "nothing\n"] {
            write_manifest(root, bad);
            assert!(matches!(
                Payload::open(root),
                Err(PayloadError::Manifest(1))
            ));
        }
        assert!(Payload::open(&root.join("none")).is_err());
        assert!(is_safe(Path::new("a/b")) && !is_safe(Path::new("")));
    }
}
