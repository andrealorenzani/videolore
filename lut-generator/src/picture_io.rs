// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Reading the pictures (REQ-399): PNG and JPEG, untrusted input, within limits.

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage};
use std::io::Cursor;
use std::path::Path;

/// Largest picture file read.
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Most pixels of a picture (as the editor's pictures).
pub const MAX_PIXELS: u64 = videolore::picture::MAX_PICTURE_PIXELS;
/// Most memory the decoder may take.
const MAX_ALLOC: u64 = 512 * 1024 * 1024;
/// Longest side of the copy the preview is drawn from.
pub const PREVIEW_SIDE: u32 = 1024;

/// A decoded picture and the smaller copy shown on screen.
pub struct Picture {
    pub full: RgbImage,
    pub preview: RgbImage,
}

impl Picture {
    pub fn of(full: RgbImage) -> Picture {
        let (w, h) = full.dimensions();
        let long = w.max(h);
        let preview = if long > PREVIEW_SIDE {
            let side =
                |s: u32| ((u64::from(s) * u64::from(PREVIEW_SIDE) / u64::from(long)) as u32).max(1);
            image::imageops::thumbnail(&full, side(w), side(h))
        } else {
            full.clone()
        };
        Picture { full, preview }
    }
}

/// The picture in `bytes`, upright (the orientation of a photo is applied). The error says
/// why it cannot be used.
pub fn decode(bytes: &[u8]) -> Result<RgbImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err("it is not a PNG or JPEG picture".into());
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(format!("it is larger than 16 megapixels ({w} x {h})"));
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    picture.apply_orientation(orientation);
    Ok(picture.into_rgb8())
}

/// The picture of the file at `path`; the error names the file.
pub fn load(path: &Path) -> Result<RgbImage, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    videolore::base::io::read_limited(path, MAX_BYTES)
        .map_err(|e| e.to_string())
        .and_then(|bytes| decode(&bytes))
        .map_err(|e| format!("Cannot open \"{name}\": {e}"))
}
