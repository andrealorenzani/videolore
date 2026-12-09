// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The inbox of a program: a private folder holding `<token>.json` and the file it names.
//! The payload is written first and the message last, each through a temporary file.

use super::Program;
use super::message::{self, Message};
use crate::base::{io as bio, private};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Most messages taken at once.
const MAX_FILES: usize = 64;

/// The inbox of `program`.
pub fn dir(root: &Path, program: Program) -> PathBuf {
    root.join(program.key()).join("inbox")
}

/// Writes `payload` and then `message` into the inbox of `to`; the message's path.
pub fn deliver(root: &Path, to: Program, message: &Message, payload: &[u8]) -> io::Result<PathBuf> {
    if !message::token_ok(&message.token) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad token"));
    }
    private::private_dir(root)?;
    let inbox = dir(root, to);
    private::private_dir(&inbox)?;
    bio::write_atomic(&inbox.join(message.payload_name()), payload)?;
    let path = inbox.join(message.file_name());
    bio::write_atomic(&path, &message.bytes())?;
    Ok(path)
}

/// Takes the messages of `own`'s inbox: each message file is removed, and one that cannot
/// be used is dropped. The caller removes the payload after reading it.
pub fn take(root: &Path, own: Program) -> Vec<(Message, PathBuf)> {
    let inbox = dir(root, own);
    let Ok(rd) = std::fs::read_dir(&inbox) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name();
        let Some(token) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
            continue;
        };
        if !message::token_ok(token) || found.len() >= MAX_FILES {
            continue;
        }
        let path = entry.path();
        let message = bio::read_limited(&path, message::MAX_BYTES)
            .ok()
            .and_then(|b| Message::parse(&b))
            .filter(|m| m.token == token);
        let _ = std::fs::remove_file(&path);
        if let Some(m) = message {
            let payload = inbox.join(m.payload_name());
            if std::fs::symlink_metadata(&payload).is_ok_and(|x| x.is_file()) {
                found.push((m, payload));
            }
        }
    }
    found
}

/// Removes the files of `own`'s inbox older than `age`.
pub fn sweep(root: &Path, own: Program, age: Duration) {
    let Ok(rd) = std::fs::read_dir(dir(root, own)) else {
        return;
    };
    for entry in rd.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|e| e >= age);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
