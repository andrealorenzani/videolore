// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Writing the LUT of the settings (REQ-398).

use std::path::{Path, PathBuf};
use videolore::grade::Grade;
use videolore::lut::Lut;
use videolore::lut::fit::PairFit;
use videolore::lut::write::Format;

/// The points per edge that can be chosen; 33 to start with.
pub const SIZES: [usize; 3] = [17, 33, 65];
pub const DEFAULT_SIZE: usize = 33;

/// The table of the settings: the change of the pair, if there is one, then the adjustments.
/// It depends on the settings only, never on the preview (REQ-396).
pub fn table(grade: &Grade, fit: Option<&PairFit>, size: usize) -> Lut {
    Lut::from_fn(size, |c| grade.apply(fit.map_or(c, |f| f.apply(c))))
}

/// `path` with the extension of `format`: another extension is kept as part of the name.
pub fn with_extension(path: &Path, format: Format) -> PathBuf {
    let wanted = format.extension();
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(wanted))
    {
        return path.to_path_buf();
    }
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(wanted);
    name.into()
}

/// Writes the file whole or not at all.
pub fn write(path: &Path, format: Format, lut: &Lut) -> Result<(), String> {
    format
        .bytes(lut)
        .and_then(|bytes| videolore::base::io::write_atomic(path, &bytes))
        .map_err(|e| format!("The LUT was not written to {}: {e}", path.display()))
}
