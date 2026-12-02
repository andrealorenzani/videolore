// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Writing a 3D LUT as `.cube`, `.3dl` or `.csp` (REQ-398). The editor's own readers of the
//! three formats are the oracle of the tests.

use super::Lut;
use std::io::{self, Write};

/// A file format a LUT can be written in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Cube,
    ThreeDl,
    Csp,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Cube, Format::ThreeDl, Format::Csp];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Cube => "cube",
            Format::ThreeDl => "3dl",
            Format::Csp => "csp",
        }
    }

    /// The file's whole content for `lut`.
    pub fn bytes(self, lut: &Lut) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        match self {
            Format::Cube => {
                // the domain is the default, written for programs that expect to read it
                writeln!(out, "DOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1")?;
                lut.write_cube(&mut out, &mut |_| true)?;
            }
            Format::ThreeDl => write_3dl(lut, &mut out)?,
            Format::Csp => write_csp(lut, &mut out)?,
        }
        Ok(out)
    }
}

/// `.3dl`: a line of 10-bit input points, then 12-bit values with blue changing fastest.
/// A reader tells the depth from the largest value, so a table whose every value is below a
/// quarter of the range cannot be written: it would be read four times too bright.
pub fn write_3dl(lut: &Lut, w: &mut impl Write) -> io::Result<()> {
    let n = lut.size();
    let q = |v: f32| (v * 4095.0).round() as u16;
    let largest = (0..n * n * n)
        .flat_map(|i| lut.at(i % n, i / n % n, i / (n * n)))
        .map(q)
        .max()
        .unwrap_or_default();
    if largest <= 1023 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "this LUT is too dark for the .3dl format: choose .cube or .csp",
        ));
    }
    let points: Vec<String> = (0..n)
        .map(|i| ((i * 1023 + (n - 1) / 2) / (n - 1)).to_string())
        .collect();
    writeln!(w, "{}", points.join(" "))?;
    for r in 0..n {
        for g in 0..n {
            for b in 0..n {
                let v = lut.at(r, g, b).map(q);
                writeln!(w, "{} {} {}", v[0], v[1], v[2])?;
            }
        }
    }
    Ok(())
}

/// Cinespace `.csp`: straight input tables, then the cube with red changing fastest.
pub fn write_csp(lut: &Lut, w: &mut impl Write) -> io::Result<()> {
    let n = lut.size();
    writeln!(w, "CSPLUTV100\n3D\n")?;
    for _ in 0..3 {
        writeln!(w, "2\n0.0 1.0\n0.0 1.0")?;
    }
    writeln!(w, "\n{n} {n} {n}")?;
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let v = lut.at(r, g, b);
                writeln!(w, "{:.6} {:.6} {:.6}", v[0], v[1], v[2])?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lut::parse_by_extension;

    fn look(c: [f32; 3]) -> [f32; 3] {
        [c[0] * 0.9 + 0.05, c[1] * c[1], 1.0 - c[2] * 0.7]
    }

    // covers: REQ-398
    #[test]
    fn what_each_format_writes_the_editor_reads_back() {
        for size in [17, 33, 65] {
            let lut = Lut::from_fn(size, look);
            for format in Format::ALL {
                let bytes = format.bytes(&lut).unwrap();
                let back = parse_by_extension(format.extension(), &bytes).unwrap();
                assert_eq!(back.size(), size, "{format:?}");
                for probe in [[0.0; 3], [1.0; 3], [0.3, 0.7, 0.1], [1.0, 0.0, 0.5]] {
                    let (a, b) = (lut.sample(probe), back.sample(probe));
                    assert!(
                        (0..3).all(|k| (a[k] - b[k]).abs() < 0.0005),
                        "{format:?} {size} {probe:?}: {a:?} {b:?}"
                    );
                }
            }
        }
    }

    // covers: REQ-398
    #[test]
    fn a_table_too_dark_for_3dl_is_refused_not_written_wrong() {
        let dark = Lut::from_fn(17, |c| c.map(|v| v * 0.2));
        let e = Format::ThreeDl.bytes(&dark).unwrap_err();
        assert!(e.to_string().contains(".cube"), "{e}");
        assert!(Format::Cube.bytes(&dark).is_ok());
    }
}
