// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The hand-off between the editor and the LUT generator (REQ-403 to REQ-405, ADR-315):
//! files in a private folder of the user on this computer. No socket, no pipe, no network.
//!
//! Each program holds a lock while it runs, which is how a sender knows it is open, and
//! reads its own inbox now and then. A sender writes the data and then a small message
//! naming it by a token; a program that is installed but not open is started afterwards.
//! A message never names a path: every file name is made here from the token.

pub mod inbox;
pub mod lock;
pub mod message;

pub use message::{Kind, Message};

use crate::siblings;
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The start argument of the editor started by a send.
pub const START_FLAG: &str = "--handoff";
/// A message older than this when the program starts is a leftover and is removed.
pub const STALE: Duration = Duration::from_secs(300);

/// The two programs that talk to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Editor,
    Generator,
}

impl Program {
    /// The name of its folder and lock.
    pub fn key(self) -> &'static str {
        match self {
            Program::Editor => "editor",
            Program::Generator => "lut-generator",
        }
    }

    /// The file name of its executable.
    pub fn executable(self) -> &'static str {
        match self {
            Program::Editor => siblings::EDITOR,
            Program::Generator => siblings::GENERATOR,
        }
    }
}

/// One program's end of the hand-off.
#[derive(Debug)]
pub struct Link {
    root: PathBuf,
    own: Program,
    /// The folder of the running program, where the other one is looked for.
    programs: PathBuf,
    /// Held while the program runs; `None` when another window of it holds it.
    lock: Option<File>,
    /// Where the LUTs received are kept for good.
    received: PathBuf,
}

/// The folder of the protocol in the user's cache (the LUTs received are not kept there).
pub fn default_root() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "videolore").map(|d| d.cache_dir().join("handoff"))
}

/// The permanent per-user folder of the LUTs received (not the cache, which the system may
/// clear while a favourite still points to a LUT).
pub fn received_root() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "videolore").map(|d| d.data_dir().join("received"))
}

impl Link {
    /// Opens the end of `own` in `root`, looking for the other program in `programs`.
    pub fn open(root: PathBuf, own: Program, programs: PathBuf) -> Link {
        let lock = lock::take(&root, own);
        if lock.is_some() {
            inbox::sweep(&root, own, STALE);
        }
        Link {
            received: root.join("received"),
            root,
            own,
            programs,
            lock,
        }
    }

    /// An end that only sends: it takes no lock and reads nothing.
    pub fn sender(root: PathBuf, own: Program, programs: PathBuf) -> Link {
        Link {
            received: root.join("received"),
            root,
            own,
            programs,
            lock: None,
        }
    }

    /// The folder where the other program is looked for.
    pub fn programs(&self) -> &Path {
        &self.programs
    }

    /// The link of the running program; `None` when the system gives no cache folder.
    pub fn of_user(own: Program) -> Option<Link> {
        let exe = std::env::current_exe().ok()?;
        let mut link = Link::open(default_root()?, own, exe.parent()?.to_path_buf());
        if let Some(kept) = received_root() {
            link.received = kept;
        }
        Some(link)
    }

    /// The folder where the LUTs received are kept: a permanent one, not the cache.
    pub fn received(&self) -> &Path {
        &self.received
    }

    /// The folder where the protocol's files are.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether `to` can be sent to: it is open, or installed next to this program. The
    /// error names it (REQ-405).
    pub fn reachable(&self, to: Program) -> Result<(), String> {
        let installed = siblings::sibling_in(&self.programs, to.executable()).is_file();
        if installed || lock::is_open(&self.root, to) {
            Ok(())
        } else {
            Err(siblings::missing_message(to.executable()))
        }
    }

    /// Sends `payload` to `to`, and starts it when it is not open. Nothing is written when
    /// it can be neither reached nor started.
    pub fn send(&self, to: Program, message: &Message, payload: &[u8]) -> Result<(), String> {
        self.reachable(to)?;
        let open = lock::is_open(&self.root, to);
        let path = inbox::deliver(&self.root, to, message, payload)
            .map_err(|e| format!("The file could not be sent: {e}"))?;
        if open {
            return Ok(());
        }
        let mut args: Vec<OsString> = Vec::new();
        if to == Program::Editor {
            args.push(START_FLAG.into());
        }
        args.push(path.into_os_string());
        siblings::launch_args_in(&self.programs, to.executable(), &args)
    }

    /// The messages waiting for this program, with the file each one names. Only the window
    /// that holds the lock reads them.
    pub fn receive(&self) -> Vec<(Message, PathBuf)> {
        if self.lock.is_none() {
            return Vec::new();
        }
        inbox::take(&self.root, self.own)
    }
}

#[cfg(test)]
mod tests;
