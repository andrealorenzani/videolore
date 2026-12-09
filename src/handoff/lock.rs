// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! "Open" means "holds its lock": the standard library's advisory file lock, released by
//! the system when the process ends, however it ends.

use super::Program;
use crate::base::private;
use std::fs::{File, TryLockError};
use std::path::Path;

fn file(root: &Path, program: Program) -> Option<File> {
    private::private_dir(root).ok()?;
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(format!("{}.lock", program.key())))
        .ok()
}

/// The lock of `program`, held as long as the file is kept; `None` when it is held already.
pub fn take(root: &Path, program: Program) -> Option<File> {
    let f = file(root, program)?;
    f.try_lock().ok()?;
    Some(f)
}

/// Whether `program` is running. A lock that could be taken is released at once.
pub fn is_open(root: &Path, program: Program) -> bool {
    file(root, program).is_some_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}
