// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The library upgrades of 4.1.0 (REQ-414): the locked versions of the libraries that were
//! upgraded do not go back. Libraries kept at an older release, and why, are in the
//! changelog.

/// The highest version of `name` in the lock file.
fn locked(lock: &str, name: &str) -> Option<(u64, u64, u64)> {
    let wanted = format!("name = \"{name}\"");
    let mut lines = lock.lines();
    let mut found = None;
    while let Some(line) = lines.next() {
        if line != wanted {
            continue;
        }
        let version = lines.next()?.strip_prefix("version = \"")?;
        let mut parts = version
            .trim_end_matches('"')
            .split(['.', '+', '-'])
            .map(|p| p.parse::<u64>().unwrap_or(0));
        let v = (parts.next()?, parts.next()?, parts.next()?);
        found = found.max(Some(v));
    }
    found
}

// covers: REQ-414
#[test]
fn the_upgraded_libraries_stay_upgraded() {
    let lock = include_str!("../Cargo.lock");
    for (name, least) in [
        ("eframe", (0, 38, 0)),
        ("egui", (0, 38, 0)),
        ("harfrust", (0, 16, 2)),
        ("skrifa", (0, 50, 0)),
        ("serde", (1, 0, 230)),
        ("serde_json", (1, 0, 157)),
        ("jiff", (1, 1, 0)),
        ("syn", (3, 0, 10)),
        ("ureq", (3, 6, 0)),
        ("rustls", (0, 23, 48)),
    ] {
        let got = locked(lock, name);
        assert!(got >= Some(least), "{name} is {got:?}, not {least:?}");
    }
}
