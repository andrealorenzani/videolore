// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The filters of a clip's vignette (REQ-409, REQ-411, ADR-313): the picture in RGB is
//! multiplied by the dark mask and screened with the bright one. The masks are one-frame PNG
//! files of the working folder, repeated by `blend` for the whole clip; the preview and the
//! export use the same filters.

use crate::vignette::{MaskFiles, Vignette};

/// Where and how a vignette is applied.
pub(super) struct Look {
    /// Makes the labels of the filters unique in the graph.
    pub label: String,
    pub vignette: Vignette,
    /// The size of the picture at this place of the chain.
    pub size: (u32, u32),
    /// The picture has transparency, which is kept as it is.
    pub layer: bool,
    /// The pixel format the chain continues in.
    pub end: &'static str,
}

/// Appends the vignette to the open chain `c` and returns the open chain that follows it.
pub(super) fn apply(
    parts: &mut Vec<String>,
    mut c: String,
    look: &Look,
    masks: &mut Vec<MaskFiles>,
) -> String {
    let files = MaskFiles {
        vignette: look.vignette,
        size: look.size,
    };
    if look.vignette.is_neutral() {
        return c;
    }
    if !masks.contains(&files) {
        masks.push(files);
    }
    let (dark, light) = look.vignette.file_names(look.size);
    let rgb = if look.layer { "gbrap" } else { "gbrp" };
    // the alpha plane is not named, so it passes unchanged
    let blend = |mode: &str| format!("blend=c0_mode={mode}:c1_mode={mode}:c2_mode={mode}");
    let n = &look.label;
    let mut stages = Vec::new();
    if look.vignette.dark > 0 {
        stages.push((dark, "multiply", 'd'));
    }
    if look.vignette.bright > 0 {
        stages.push((light, "screen", 'l'));
    }
    if c.ends_with(']') {
        c.push_str(&format!("format={rgb}"));
    } else {
        c.push_str(&format!(",format={rgb}"));
    }
    for (file, mode, tag) in stages {
        parts.push(format!("{c}[{n}{tag}a]"));
        parts.push(format!("movie=filename={file},format={rgb}[{n}{tag}m]"));
        c = format!("[{n}{tag}a][{n}{tag}m]{}", blend(mode));
    }
    c.push_str(&format!(",format={}", look.end));
    c
}
