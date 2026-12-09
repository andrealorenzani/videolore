// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Project format 18 (4.1.0): timer items and clip vignettes; the refusal by older programs
//! (REQ-029, REQ-406 to REQ-411).

use super::*;
use crate::text::TextItem;
use crate::timer::{TimerMode, TimerSpec};
use crate::vignette::Vignette;

fn json_of(p: &Project) -> String {
    to_json(p, std::path::Path::new("/tmp/x.vlproj")).unwrap()
}

fn reopened(json: &str) -> Project {
    from_json_noted(json, std::path::Path::new("/tmp"))
        .unwrap()
        .0
}

fn two_clips() -> Project {
    let mut p = Project::default();
    let id = p.new_media_id();
    let m = crate::timeline::tests::media(id.0, 8, true);
    p.add_media(m.clone());
    p.timeline.append(&m).unwrap();
    p.timeline.append(&m).unwrap();
    p
}

// covers: REQ-406, REQ-407, REQ-408, REQ-409, REQ-410, REQ-411
#[test]
fn format_18_keeps_timers_and_vignettes_and_a_newer_file_is_refused() {
    let mut p = two_clips();
    // without a timer or a vignette nothing new is written
    let plain = json_of(&p);
    assert!(plain.contains("\"schema_version\": 18"), "{plain}");
    assert!(!plain.contains("\"vignette\"") && !plain.contains("\"timer\""));
    let clip = p.timeline.clips[1].id;
    let mut v = Vignette::new((320, 240));
    (v.dark, v.keep_circle) = (70, true);
    p.timeline.set_vignette(clip, Some(v)).unwrap();
    let spec = TimerSpec {
        mode: TimerMode::Growing,
        set_secs: 95,
        fade_out_at_zero: true,
    };
    let id = p.texts.new_id();
    p.texts
        .add(TextItem::new_timer(id, spec, Micros(1_000_000)))
        .unwrap();
    let json = json_of(&p);
    for field in [
        "\"vignette\"",
        "\"keep_circle\": true",
        "\"timer\"",
        "\"mode\": \"growing\"",
        "\"fade_out_at_zero\": true",
    ] {
        assert!(json.contains(field), "{field}: {json}");
    }
    let q = reopened(&json);
    assert_eq!(q.timeline.clips[1].vignette, Some(v));
    assert_eq!(q.timeline.clips[0].vignette, None);
    assert_eq!(q.texts.items, p.texts.items);
    // a format 17 file opens unchanged
    let old = reopened(&plain.replace("\"schema_version\": 18", "\"schema_version\": 17"));
    assert_eq!(old.timeline, two_clips().timeline);
    // a newer file is refused
    let newer = plain.replace("\"schema_version\": 18", "\"schema_version\": 19");
    assert_eq!(
        from_json(&newer, std::path::Path::new("/tmp")).unwrap_err(),
        ProjectError::TooNew(19)
    );
    // a damaged vignette is brought into range, a damaged timer refuses the file
    let wild = json.replace("\"dark\": 70", "\"dark\": 250");
    assert_eq!(
        reopened(&wild).timeline.clips[1].vignette.unwrap().dark,
        100
    );
    let long = json.replace("\"set_secs\": 95", "\"set_secs\": 4000000");
    assert!(from_json(&long, std::path::Path::new("/tmp")).is_err());
}
