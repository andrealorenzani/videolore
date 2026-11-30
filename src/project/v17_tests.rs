// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Project format 17 (3.3.0): Reverse bullet time, cross dissolve, fade colour and added
//! audio tracks; the refusal by older programs (REQ-029, REQ-378..387).

use super::*;
use crate::added::AddedTrack;
use crate::bullet::{Bullet, Rotation};
use crate::frame::Rgb;
use crate::media::AudioTrack;
use crate::time::Micros;

fn json_of(p: &Project) -> String {
    to_json(p, std::path::Path::new("/tmp/x.vlproj")).unwrap()
}

fn reopened(json: &str) -> (Project, Vec<String>) {
    let (p, mut notes, _) = from_json_noted(json, std::path::Path::new("/tmp")).unwrap();
    notes.retain(|n| !n.ends_with(".mp4"));
    (p, notes)
}

/// Two clips of 8 s of a 360 file with two audio tracks.
fn two_clips() -> Project {
    let mut p = Project::default();
    let id = p.new_media_id();
    let mut m = crate::timeline::tests::media(id.0, 8, true);
    m.format.spherical = Some(true);
    m.format.width = 1920;
    m.format.height = 960;
    m.format.audio_tracks = Some(
        (0..2)
            .map(|ordinal| AudioTrack {
                ordinal,
                language: None,
                title: None,
                channels: 2,
            })
            .collect(),
    );
    p.add_media(m.clone());
    p.timeline.append(&m).unwrap();
    p.timeline.append(&m).unwrap();
    p
}

fn everything() -> Project {
    let mut p = two_clips();
    let (a, b) = (p.timeline.clips[0].id, p.timeline.clips[1].id);
    p.timeline.toggle_fade(0).unwrap();
    p.timeline.set_dissolve(0, true).unwrap();
    p.timeline
        .set_fade_colour(a, true, Rgb(255, 255, 255))
        .unwrap();
    p.timeline
        .set_fade_colour(b, false, Rgb(255, 0, 0))
        .unwrap();
    let bullet = Bullet {
        rotation: Rotation::Vertical,
        ..Bullet::new(Micros(4_000_000))
    };
    p.timeline.set_bullet(a, Some(bullet)).unwrap();
    let added = AddedTrack {
        ordinal: 1,
        separate: true,
        volume: 40,
    };
    p.timeline.set_added_track(b, 1, Some(added)).unwrap();
    p
}

// covers: REQ-029, REQ-378, REQ-383, REQ-385, REQ-386, REQ-387
#[test]
fn format_17_keeps_the_new_settings_and_older_programs_are_told_to_update() {
    let p = everything();
    let json = json_of(&p);
    assert!(json.contains("\"schema_version\": 17"), "{json}");
    for field in [
        "\"bullet\"",
        "\"rotation\": \"vertical\"",
        "\"dissolve_in\": true",
        "\"fade_in_colour\": \"#FFFFFF\"",
        "\"fade_out_colour\": \"#FF0000\"",
        "\"added_tracks\"",
    ] {
        assert!(json.contains(field), "{field}: {json}");
    }
    let (q, notes) = reopened(&json);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(q.timeline, p.timeline);
    let newer = json.replace("\"schema_version\": 17", "\"schema_version\": 18");
    assert_eq!(
        from_json(&newer, std::path::Path::new("/tmp")).unwrap_err(),
        ProjectError::TooNew(18)
    );
    // a file of 16 has none of them and reads as before
    let old = json_of(&two_clips()).replace("\"schema_version\": 17", "\"schema_version\": 16");
    let (q, notes) = reopened(&old);
    assert!(notes.is_empty());
    assert_eq!(q.timeline.clips[0].bullet, None);
    assert_eq!(q.timeline.clips[0].fade_in_colour, Rgb::BLACK);
}

// covers: REQ-378, REQ-385, REQ-386
#[test]
fn what_a_clip_cannot_have_is_dropped_with_a_note() {
    let json = json_of(&everything());
    // a track the file does not have, and a rotation shorter than allowed
    let damaged = json
        .replace(
            "\"ordinal\": 1,\n            \"separate\"",
            "\"ordinal\": 7,\n            \"separate\"",
        )
        .replace("\"turn\": 4000000", "\"turn\": 1");
    assert_ne!(damaged, json);
    let (q, notes) = reopened(&damaged);
    assert!(q.timeline.clips[0].bullet.is_none());
    assert!(q.timeline.clips[1].added_tracks.is_empty(), "{notes:?}");
    assert!(
        notes.iter().any(|n| n.contains("added audio track")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("bullet time")), "{notes:?}");
    // a dissolve without its fade is forgotten
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v["timeline"]["fades"] = serde_json::json!([]);
    let (q, _) = reopened(&v.to_string());
    assert!(!q.timeline.clips[1].dissolve_in);
    // a colour must be #RRGGBB
    let bad = json.replace("#FF0000", "red");
    assert!(from_json(&bad, std::path::Path::new("/tmp")).is_err());
    // a file that is not 360 any more keeps the effect without drawing it
    let flat = json.replace("\"spherical\": true", "\"spherical\": false");
    let (q, notes) = reopened(&flat);
    let c = q.timeline.clips[0];
    assert!(c.bullet.is_some_and(|b| b.off) && c.bullet_map().is_none());
    assert!(
        notes.iter().any(|n| n.contains("not a 360 video")),
        "{notes:?}"
    );
}
