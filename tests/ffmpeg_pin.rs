// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The pinned ffmpeg of the installers is a fixed, published build (REQ-402): the BtbN
//! provider removes its daily builds, so a pin must be a month-end build.

use videolore::packaging::{TARGETS, ffmpeg_pin, is_sha256};

/// True when the BtbN release tag in `url` (`autobuild-YYYY-MM-DD-hh-mm`) is dated the last
/// day of its month.
fn is_month_end(url: &str) -> bool {
    let Some(tag) = url.split("/autobuild-").nth(1) else {
        return false;
    };
    let parts: Vec<u32> = tag
        .split(['-', '/'])
        .take(3)
        .filter_map(|p| p.parse().ok())
        .collect();
    let [year, month, day] = parts[..] else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    day == last
}

#[test]
fn a_month_end_tag_is_told_from_a_daily_one() {
    let url = |d: &str| format!("https://x/releases/download/autobuild-{d}-12-45/f.zip");
    for yes in ["2026-11-30", "2026-10-31", "2028-02-29", "2026-02-28"] {
        assert!(is_month_end(&url(yes)), "{yes}");
    }
    for no in ["2026-11-27", "2028-02-28", "2026-13-31", "latest"] {
        assert!(!is_month_end(&url(no)), "{no}");
    }
    assert!(!is_month_end("https://x/latest/f.zip"));
}

// covers: REQ-402
#[test]
fn every_pin_is_a_published_fixed_build_with_its_checksum() {
    for target in TARGETS {
        let pin = ffmpeg_pin(target).unwrap_or_else(|| panic!("no pin for {target}"));
        let files: &[(&str, &str)] = if target == "macos-aarch64" {
            &[
                ("ffmpeg_url", "ffmpeg_sha256"),
                ("ffprobe_url", "ffprobe_sha256"),
            ]
        } else {
            &[("url", "sha256")]
        };
        let version = pin.get("version").expect("a version");
        for (url, sha) in files {
            let url = pin.get(url).expect("a URL");
            assert!(
                is_sha256(pin.get(sha).expect("a checksum")),
                "{target} {sha}"
            );
            assert!(
                !url.contains("latest") && !url.contains("snapshot"),
                "{url}"
            );
            if target != "macos-aarch64" {
                assert!(is_month_end(url), "{target}: {url} is a daily build");
                assert!(url.contains(version), "{url} is not {version}");
            } else {
                assert!(url.contains(&format!("_{version}/")), "{url}");
            }
        }
        // the About screen shows these (REQ-031): the notices name the same release line
        let line = version.split('-').next().unwrap();
        for notices in [
            include_str!("../packaging/notices/third-party.txt"),
            include_str!("../packaging/notices/third-party-player.txt"),
            include_str!("../packaging/notices/third-party-screen-spy.txt"),
        ] {
            assert!(
                notices.contains(&format!("Version:  {line} (exact build")),
                "{target}: notices do not name {line}"
            );
        }
    }
}
