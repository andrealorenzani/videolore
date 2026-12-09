// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The vignette of a clip (4.1.0, REQ-409 to REQ-411, ADR-313): an ellipse on the picture,
//! darker outside and brighter inside, blended over a soft band. Pure: the shape, the two
//! 8-bit grey masks ffmpeg blends with the picture (multiply by the dark one, screen with the
//! bright one), their PNG bytes and the reference formula.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// Default Dark edge, Bright centre and Softness, in percent (REQ-411).
pub const DEFAULT_DARK: u8 = 50;
pub const DEFAULT_BRIGHT: u8 = 20;
pub const DEFAULT_SOFTNESS: u8 = 80;
/// The default diameter, in thousandths of the shorter side of the picture (REQ-410).
const DEFAULT_DIAMETER: u32 = 800;
/// Smallest and largest radius, in thousandths of the picture's width or height.
pub const RADIUS_MIN: u16 = 10;
pub const RADIUS_MAX: u16 = 2000;
/// Masks kept in memory (R-41-5).
const CACHED: usize = 16;
/// Largest side of a mask.
const MAX_SIDE: u32 = 16_384;

/// The vignette of one clip. The centre and the radii are thousandths of the picture's width
/// (`cx`, `rx`) and height (`cy`, `ry`), so the shape is the same at every size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Vignette {
    pub dark: u8,
    pub bright: u8,
    pub softness: u8,
    pub cx: u16,
    pub cy: u16,
    pub rx: u16,
    pub ry: u16,
    /// Both radii are the same number of pixels (REQ-410).
    #[serde(default)]
    pub keep_circle: bool,
}

fn thousandths(px: f64, side: u32) -> u16 {
    let v = (px * 1000.0 / f64::from(side.max(1))).round();
    v.clamp(f64::from(RADIUS_MIN), f64::from(RADIUS_MAX)) as u16
}

impl Vignette {
    /// The vignette a clip gets on a picture of `w` x `h`: a centred circle of 80 % of the
    /// shorter side with the default settings.
    pub fn new((w, h): (u32, u32)) -> Vignette {
        let r = f64::from(w.min(h)) * f64::from(DEFAULT_DIAMETER) / 2000.0;
        Vignette {
            dark: DEFAULT_DARK,
            bright: DEFAULT_BRIGHT,
            softness: DEFAULT_SOFTNESS,
            cx: 500,
            cy: 500,
            rx: thousandths(r, w),
            ry: thousandths(r, h),
            keep_circle: false,
        }
    }

    /// Every value inside its range (a project file is untrusted input).
    pub fn clamped(self) -> Vignette {
        Vignette {
            dark: self.dark.min(100),
            bright: self.bright.min(100),
            softness: self.softness.min(100),
            cx: self.cx.min(1000),
            cy: self.cy.min(1000),
            rx: self.rx.clamp(RADIUS_MIN, RADIUS_MAX),
            ry: self.ry.clamp(RADIUS_MIN, RADIUS_MAX),
            keep_circle: self.keep_circle,
        }
    }

    /// True when the picture is not changed (REQ-411).
    pub fn is_neutral(&self) -> bool {
        self.dark == 0 && self.bright == 0
    }

    /// The centre and the radii in pixels of a picture of `w` x `h`. A circle takes the
    /// smaller of the two radii.
    pub fn pixels(&self, (w, h): (u32, u32)) -> (f64, f64, f64, f64) {
        let of = |v: u16, side: u32| f64::from(v) * f64::from(side) / 1000.0;
        let (mut rx, mut ry) = (of(self.rx, w), of(self.ry, h));
        if self.keep_circle {
            rx = rx.min(ry);
            ry = rx;
        }
        (of(self.cx, w), of(self.cy, h), rx.max(0.5), ry.max(0.5))
    }

    /// The same vignette with the radii given in pixels of a `w` x `h` picture.
    pub fn with_radii(mut self, rx: f64, ry: f64, (w, h): (u32, u32)) -> Vignette {
        let (rx, ry) = if self.keep_circle {
            let r = rx.max(0.0);
            (r, r)
        } else {
            (rx, ry)
        };
        self.rx = thousandths(rx, w);
        self.ry = thousandths(ry, h);
        self
    }

    /// Keep circle on or off; switching it on makes the shape a circle of the smaller radius.
    pub fn with_keep_circle(mut self, on: bool, frame: (u32, u32)) -> Vignette {
        let (_, _, rx, ry) = self.pixels(frame);
        self.keep_circle = on;
        let r = rx.min(ry);
        let (rx, ry) = if on { (r, r) } else { (rx, ry) };
        self.with_radii(rx, ry, frame)
    }

    /// How far into the dark part a point at `r` radii from the centre is, 0 to 1: a smooth
    /// step over a band around the ellipse (a sharp edge at Softness 0).
    pub fn band(&self, r: f64) -> f64 {
        let half = f64::from(self.softness) / 200.0;
        if half <= 0.0 {
            return if r > 1.0 { 1.0 } else { 0.0 };
        }
        let t = ((r - (1.0 - half)) / (2.0 * half)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The two masks of a `w` x `h` picture: what the picture is multiplied by (255 = as it
    /// is) and what is screened over it (0 = nothing).
    pub fn masks(&self, size: (u32, u32)) -> (Vec<u8>, Vec<u8>) {
        let (cx, cy, rx, ry) = self.pixels(size);
        let (dark, bright) = (f64::from(self.dark) / 100.0, f64::from(self.bright) / 100.0);
        let n = size.0 as usize * size.1 as usize;
        let (mut d, mut l) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for y in 0..size.1 {
            let dy = (f64::from(y) + 0.5 - cy) / ry;
            for x in 0..size.0 {
                let dx = (f64::from(x) + 0.5 - cx) / rx;
                let s = self.band((dx * dx + dy * dy).sqrt());
                d.push((255.0 * (1.0 - dark * s)).round() as u8);
                l.push((255.0 * bright * (1.0 - s)).round() as u8);
            }
        }
        (d, l)
    }

    /// The names of the two mask files of a `size` picture, for a working folder.
    pub fn file_names(&self, size: (u32, u32)) -> (String, String) {
        let digest = Sha256::digest(format!("{self:?}|{size:?}").as_bytes());
        let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        (format!("vig-{hex}-d.png"), format!("vig-{hex}-l.png"))
    }
}

/// The output of one colour value: `in` multiplied by `dark`, then screened with `light`.
pub fn blend(input: u8, dark: u8, light: u8) -> u8 {
    let m = f64::from(input) * f64::from(dark) / 255.0;
    (255.0 - (255.0 - m) * f64::from(255 - light) / 255.0).round() as u8
}

/// The mask files a render needs: the vignette and the size of the picture it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskFiles {
    pub vignette: Vignette,
    pub size: (u32, u32),
}

type Pngs = Arc<(Vec<u8>, Vec<u8>)>;
type Cached = Vec<((Vignette, (u32, u32)), Pngs)>;

static CACHE: Mutex<Cached> = Mutex::new(Vec::new());

fn png(grey: &[u8], (w, h): (u32, u32)) -> std::io::Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(grey, w, h, image::ExtendedColorType::L8)
        .map_err(std::io::Error::other)?;
    Ok(out)
}

impl MaskFiles {
    /// The PNG bytes of the two masks, from the cache when they were made before.
    fn pngs(&self) -> std::io::Result<Pngs> {
        let key = (self.vignette, self.size);
        if let Ok(c) = CACHE.lock()
            && let Some((_, hit)) = c.iter().find(|(k, _)| *k == key)
        {
            return Ok(hit.clone());
        }
        let (w, h) = self.size;
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(std::io::Error::other("a picture size no mask is made for"));
        }
        let (d, l) = self.vignette.masks(self.size);
        let made = Arc::new((png(&d, self.size)?, png(&l, self.size)?));
        if let Ok(mut c) = CACHE.lock() {
            if c.len() >= CACHED {
                c.remove(0);
            }
            c.push((key, made.clone()));
        }
        Ok(made)
    }

    /// Writes the two masks into the working folder `dir` (once: the name tells the content).
    pub fn write(&self, dir: &std::path::Path) -> std::io::Result<()> {
        let (dn, ln) = self.vignette.file_names(self.size);
        let (d, l) = (dir.join(dn), dir.join(ln));
        if d.exists() && l.exists() {
            return Ok(());
        }
        let made = self.pngs()?;
        std::fs::write(d, &made.0)?;
        std::fs::write(l, &made.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: (u32, u32) = (200, 100);

    // covers: REQ-410
    #[test]
    fn the_default_is_a_centred_circle_and_keep_circle_stays_round() {
        let v = Vignette::new(F);
        // 80 % of the shorter side (100): a radius of 40 px on both axes
        assert_eq!(v.pixels(F), (100.0, 50.0, 40.0, 40.0));
        assert_eq!((v.dark, v.bright, v.softness), (50, 20, 80));
        assert!(!v.keep_circle);
        let ellipse = v.with_radii(60.0, 40.0, F);
        assert_eq!(ellipse.pixels(F), (100.0, 50.0, 60.0, 40.0));
        // on: the smaller radius on both axes; every new size stays round
        let round = ellipse.with_keep_circle(true, F);
        assert_eq!(round.pixels(F), (100.0, 50.0, 40.0, 40.0));
        let bigger = round.with_radii(70.0, 10.0, F);
        let (_, _, rx, ry) = bigger.pixels(F);
        assert_eq!((rx, ry), (70.0, 70.0));
        // and at another size of the same shape of picture
        let (_, _, rx, ry) = bigger.pixels((400, 200));
        assert_eq!(rx, ry);
        let free = bigger.with_keep_circle(false, F);
        assert_eq!(free.pixels(F), (100.0, 50.0, 70.0, 70.0));
        // a damaged value is brought into range
        let wild = Vignette {
            dark: 200,
            cx: 9000,
            rx: 0,
            ry: 60_000,
            ..v
        }
        .clamped();
        assert_eq!(
            (wild.dark, wild.cx, wild.rx, wild.ry),
            (100, 1000, RADIUS_MIN, RADIUS_MAX)
        );
    }

    // covers: REQ-411
    #[test]
    fn nothing_changes_at_zero_the_edge_is_sharp_at_softness_zero_and_smooth_otherwise() {
        let mut v = Vignette::new(F);
        (v.dark, v.bright) = (0, 0);
        assert!(v.is_neutral());
        let (d, l) = v.masks(F);
        assert!(d.iter().all(|&x| x == 255) && l.iter().all(|&x| x == 0));
        for input in [0u8, 1, 127, 254, 255] {
            assert_eq!(blend(input, 255, 0), input);
        }
        (v.dark, v.bright, v.softness) = (50, 20, 0);
        let (d, l) = v.masks(F);
        let at = |m: &[u8], x: usize, y: usize| m[y * 200 + x];
        // inside the circle of 40 px: not darkened, brightened; outside: darkened only
        assert_eq!((at(&d, 100, 50), at(&l, 100, 50)), (255, 51));
        assert_eq!((at(&d, 139, 50), at(&l, 139, 50)), (255, 51));
        assert_eq!((at(&d, 141, 50), at(&l, 141, 50)), (128, 0));
        assert!(d.iter().all(|&x| x == 255 || x == 128), "a sharp step");
        v.softness = 80;
        assert_eq!(v.band(0.5), 0.0);
        assert_eq!(v.band(1.0), 0.5);
        assert_eq!(v.band(1.5), 1.0);
        let (d, _) = v.masks(F);
        assert!(at(&d, 141, 50) < 255 && at(&d, 141, 50) > 128);
        assert_eq!(blend(200, 128, 0), 100);
        assert_eq!(blend(100, 255, 51), 131);
    }

    // covers: REQ-411
    #[test]
    fn the_mask_files_are_grey_png_files_named_by_their_content() {
        let dir = tempfile::tempdir().unwrap();
        let m = MaskFiles {
            vignette: Vignette::new(F),
            size: F,
        };
        m.write(dir.path()).unwrap();
        m.write(dir.path()).unwrap();
        let (d, l) = m.vignette.file_names(F);
        let (md, ml) = m.vignette.masks(F);
        for (name, want) in [(&d, md), (&l, ml)] {
            let img = image::open(dir.path().join(name)).unwrap();
            assert_eq!(img.to_luma8().into_raw(), want);
        }
        let mut other = m.vignette;
        other.dark = 51;
        assert_ne!(other.file_names(F).0, d);
        assert_ne!(m.vignette.file_names((100, 100)).0, d);
        let none = MaskFiles { size: (0, 10), ..m };
        assert!(none.write(dir.path().join("x").as_path()).is_err());
    }
}
