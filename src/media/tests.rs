// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::ffmpeg::fake::{FakeRunner, fail, ok};

use crate::ffmpeg::CmdOutput;

/// A runner whose processes never finish on their own (real `run_within`).
struct Stuck(FakeRunner);

impl Runner for Stuck {
    fn run(&self, p: &Path, a: &[std::ffi::OsString]) -> std::io::Result<CmdOutput> {
        self.0.run(p, a)
    }
    fn spawn_in(
        &self,
        p: &Path,
        a: &[std::ffi::OsString],
        c: Option<&Path>,
    ) -> std::io::Result<Box<dyn crate::ffmpeg::Process>> {
        self.0.spawn_in(p, a, c)
    }
}

// covers: REQ-057
#[test]
fn hostile_names_and_slow_files_are_handled() {
    // control characters and direction overrides never reach the screen as such
    let name = display_name(Path::new("/x/evil\u{202E}4pm.exe\nline\u{2066}.mp4"));
    assert_eq!(name, "evil\u{FFFD}4pm.exe\u{FFFD}line\u{FFFD}.mp4");
    assert_eq!(display_name(Path::new("/x/holiday.mp4")), "holiday.mp4");
    // ffprobe that never answers is stopped
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("slow.mp4");
    std::fs::write(&f, b"x").unwrap();
    let stuck = Stuck(FakeRunner::default().on(|_, _| ok("")).holding_streams());
    let limit = std::time::Duration::from_secs(5);
    let mut last = None;
    let best = crate::base::testing::best_of(5, limit, || {
        let t = std::time::Instant::now();
        last = Some(
            probe_within(
                &stuck,
                Path::new("ffprobe"),
                &f,
                MediaId(1),
                std::time::Duration::from_millis(50),
            )
            .unwrap_err(),
        );
        t.elapsed()
    });
    let e = last.unwrap();
    assert_eq!(e, MediaError::TooSlow("slow.mp4".into()));
    assert!(e.to_string().contains("in time"));
    assert!(best < limit);
    assert_eq!(PROBE_TIMEOUT.as_secs(), 30);
}

pub const MP4_JSON: &str = r#"{
      "streams": [
        {"codec_type": "video", "codec_name": "h264", "width": 1280, "height": 720,
         "avg_frame_rate": "30/1", "r_frame_rate": "30/1", "bit_rate": "2000000"},
        {"codec_type": "audio", "codec_name": "aac", "sample_rate": "48000", "channels": 2,
         "bit_rate": "128000"}
      ],
      "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "5.000000", "bit_rate": "2200000"}
    }"#;

#[test]
fn parses_video_with_audio() {
    let (d, f) = parse_ffprobe(MP4_JSON, Path::new("/a/clip.mp4")).unwrap();
    assert_eq!(d, Micros(5_000_000));
    assert_eq!(f.container, "mp4");
    assert_eq!(f.vcodec.as_deref(), Some("h264"));
    assert_eq!(f.acodec.as_deref(), Some("aac"));
    assert_eq!((f.width, f.height), (1280, 720));
    assert_eq!(f.fps, Fps::new(30, 1));
    assert_eq!(f.bit_rate, Some(2_000_000));
    assert_eq!(f.sample_rate, Some(48_000));
    assert_eq!(f.channels, Some(2));
    assert_eq!(f.pixels(), 921_600);
    assert_eq!(f.describe(), "1280x720 30 fps h264/aac mp4");
}

// covers: REQ-002
#[test]
fn audio_only_and_cover_art() {
    let j = r#"{"streams":[{"codec_type":"video","codec_name":"mjpeg","width":10,"height":10,
            "disposition":{"attached_pic":1}},
            {"codec_type":"audio","codec_name":"mp3","duration":"3.5"}],
            "format":{"format_name":"mp3"}}"#;
    let (d, f) = parse_ffprobe(j, Path::new("song.mp3")).unwrap();
    assert_eq!(d, Micros(3_500_000));
    assert!(!f.has_video());
    assert!(f.has_audio());
    assert_eq!(f.container, "mp3");
    assert_eq!(f.describe(), "-/mp3 mp3");
}

// covers: REQ-002
#[test]
fn rejects_garbage_defensively() {
    let p = Path::new("x.txt");
    assert_eq!(
        parse_ffprobe("not json", p),
        Err(MediaError::Unreadable("x.txt".into()))
    );
    assert_eq!(
        parse_ffprobe("{}", p),
        Err(MediaError::Unreadable("x.txt".into()))
    );
    assert_eq!(
        parse_ffprobe(r#"{"format":{},"streams":[]}"#, p),
        Err(MediaError::NoStreams("x.txt".into()))
    );
    assert_eq!(
        parse_ffprobe(
            r#"{"format":{"duration":"N/A"},"streams":[{"codec_type":"audio","codec_name":"aac"}]}"#,
            p
        ),
        Err(MediaError::NoDuration("x.txt".into()))
    );
    assert_eq!(
        parse_ffprobe(
            r#"{"format":{"duration":"1"},"streams":[{"codec_type":"video","codec_name":"h264"}]}"#,
            p
        ),
        Err(MediaError::Unreadable("x.txt".into()))
    );
}

#[test]
fn fps_fallback_and_containers() {
    let j = r#"{"format":{"duration":2,"format_name":"matroska,webm","bit_rate":900},
            "streams":[{"codec_type":"video","codec_name":"vp9","width":640,"height":360,
            "avg_frame_rate":"0/0","r_frame_rate":"0/0"}]}"#;
    let (_, f) = parse_ffprobe(j, Path::new("a.webm")).unwrap();
    assert_eq!(f.fps, Fps::new(30, 1));
    assert_eq!(f.container, "webm");
    assert_eq!(f.bit_rate, Some(900));
    assert_eq!(
        normalize_container("matroska,webm", Path::new("a.mkv")),
        "matroska"
    );
    assert_eq!(normalize_container("mov,mp4", Path::new("a.MOV")), "mov");
    assert_eq!(normalize_container("avi", Path::new("a.avi")), "avi");
    assert_eq!(display_name(Path::new("/")), "/");
}

// covers: REQ-002
#[test]
fn probe_rejects_missing_and_unreadable_files() {
    let dir = tempfile::tempdir().unwrap();
    let r = FakeRunner::default().on(|_, _| fail("Invalid data"));
    let missing = dir.path().join("nope.mp4");
    assert_eq!(
        probe(&r, Path::new("ffprobe"), &missing, MediaId(1)),
        Err(MediaError::NotAFile("nope.mp4".into()))
    );
    let txt = dir.path().join("notes.txt");
    std::fs::write(&txt, "hello").unwrap();
    let e = probe(&r, Path::new("ffprobe"), &txt, MediaId(1)).unwrap_err();
    assert_eq!(e, MediaError::Unreadable("notes.txt".into()));
    assert!(e.to_string().contains("notes.txt"));
    let none = FakeRunner::default();
    assert!(matches!(
        probe(&none, Path::new("ffprobe"), &txt, MediaId(1)),
        Err(MediaError::Ffprobe(_))
    ));
    let good = FakeRunner::default().on(|_, _| ok(MP4_JSON));
    let m = probe(&good, Path::new("ffprobe"), &txt, MediaId(7)).unwrap();
    assert_eq!(m.id, MediaId(7));
    assert_eq!(m.name, "notes.txt");
    assert!(m.path.is_absolute());
    assert!(m.has_video());
    assert_eq!(m.kind(), MediaKind::Video);
    assert!(m.is_ready());
    assert!(m.proxy_path().is_none());
    let a = MediaItem::analysing(MediaId(3), Path::new("x/clip.mov"));
    assert_eq!(a.status, MediaStatus::Analysing);
    assert_eq!(a.name, "clip.mov");
    assert!(a.path.is_absolute());
    assert_eq!(a.kind(), MediaKind::Audio);
}

// covers: REQ-253
#[test]
fn picture_subtitle_tracks_are_recorded_with_their_stream_number_and_kind() {
    let json = r#"{
          "streams": [
            {"codec_type": "video", "codec_name": "h264", "width": 640, "height": 360},
            {"codec_type": "subtitle", "codec_name": "subrip"},
            {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle",
             "tags": {"language": "eng", "title": "Full\u202e"}},
            {"codec_type": "subtitle", "codec_name": "dvd_subtitle", "tags": {"language": "bad code!"}},
            {"codec_type": "subtitle", "codec_name": "dvb_subtitle"},
            {"codec_type": "subtitle", "codec_name": "mov_text"}
          ],
          "format": {"format_name": "matroska,webm", "duration": "5.0"}
        }"#;
    let (_, f) = parse_ffprobe(json, Path::new("/a/film.mkv")).unwrap();
    let kinds: Vec<(u8, &str)> = f
        .picture_tracks
        .iter()
        .map(|t| (t.ordinal, t.kind.as_str()))
        .collect();
    // the ordinal counts every subtitle stream, the text ones too
    assert_eq!(kinds, [(1, "pgs"), (2, "dvd"), (3, "dvb")]);
    assert_eq!(f.picture_tracks[0].label(), "English — Full\u{FFFD}");
    assert_eq!(f.picture_tracks[1].language, None);
    assert_eq!(f.picture_tracks[1].label(), "Track 3");
    // the text tracks are as before
    assert_eq!(f.subtitle_tracks.as_ref().unwrap().len(), 2);
    // a file without them writes nothing new into a project
    let (_, g) = parse_ffprobe(
            r#"{"streams":[{"codec_type":"video","codec_name":"h264","width":8,"height":8}],"format":{"duration":"1"}}"#,
            Path::new("/a/b.mkv"),
        )
        .unwrap();
    assert!(g.picture_tracks.is_empty());
    assert!(
        !serde_json::to_string(&g)
            .unwrap()
            .contains("picture_tracks")
    );
    // hostile: more tracks than the cap
    let mut streams = Vec::new();
    for _ in 0..1_000 {
        streams
            .push(serde_json::json!({"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}));
    }
    assert_eq!(picture_tracks(&streams).len(), MAX_SUBTITLE_TRACKS);
    // a stored track with an unknown kind or a hostile title is dropped or made safe
    let bad = PictureTrack {
        ordinal: 0,
        kind: "x".into(),
        language: None,
        title: None,
    };
    assert!(bad.clone().sanitised().is_none());
    let ok = PictureTrack {
        kind: "pgs".into(),
        title: Some("a\u{7}b".into()),
        language: Some("bad code!".into()),
        ..bad
    };
    let ok = ok.sanitised().unwrap();
    assert_eq!(
        (ok.language, ok.title.as_deref()),
        (None, Some("a\u{FFFD}b"))
    );
}

// covers: REQ-340
#[test]
fn every_audio_track_is_recorded_with_its_language_title_and_channels() {
    let probe = |audio: &str| {
        let json = format!(
            r#"{{"streams": [
                  {{"codec_type": "video", "codec_name": "h264", "width": 64, "height": 64}}
                  {audio}],
                  "format": {{"format_name": "matroska,webm", "duration": "2"}}}}"#
        );
        parse_ffprobe(&json, Path::new("/a/film.mkv")).unwrap().1
    };
    // no sound, one track, two tracks
    assert_eq!(probe("").audio_tracks, Some(vec![]));
    let one = probe(r#", {"codec_type": "audio", "codec_name": "aac", "channels": 2}"#);
    let t = one.audio_tracks.unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].ordinal, t[0].channels), (0, 2));
    assert_eq!(t[0].label(), "Track 1 (stereo)");
    let two = probe(
        r#", {"codec_type": "audio", "codec_name": "aac", "channels": 2,
                  "tags": {"language": "eng", "title": "Main\u0007"}},
                {"codec_type": "subtitle", "codec_name": "subrip"},
                {"codec_type": "audio", "codec_name": "ac3", "channels": 6,
                  "tags": {"language": "bad code!"}},
                {"codec_type": "audio", "codec_name": "aac", "channels": 1}"#,
    );
    let t = two.audio_tracks.unwrap();
    // the ordinal counts the audio streams only (-map 0:a:N)
    assert_eq!(t.iter().map(|x| x.ordinal).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(t[0].label(), "English — Main\u{FFFD} (stereo)");
    assert_eq!(t[1].language, None, "a bad language code is dropped");
    assert_eq!(t[1].label(), "Track 2 (6 channels)");
    assert_eq!(t[2].label(), "Track 3 (mono)");
    // hostile: more tracks than the cap, a huge title
    let mut streams = Vec::new();
    for _ in 0..100 {
        streams.push(
            serde_json::json!({"codec_type": "audio", "codec_name": "aac",
                "channels": 99999, "tags": {"title": "x".repeat(100_000)}}),
        );
    }
    let t = audio_tracks(&streams);
    assert_eq!(t.len(), MAX_AUDIO_TRACKS);
    assert!(t[0].title.as_ref().unwrap().chars().count() <= MAX_TRACK_TITLE);
    assert_eq!(t[0].channels, 64);
}

// covers: REQ-086, REQ-057
#[test]
fn text_subtitle_tracks_are_recorded_and_pictures_ignored() {
    let json = r#"{
          "streams": [
            {"codec_type": "video", "codec_name": "h264", "width": 640, "height": 360,
             "avg_frame_rate": "25/1"},
            {"codec_type": "audio", "codec_name": "aac"},
            {"codec_type": "subtitle", "codec_name": "subrip",
             "tags": {"language": "ita", "title": "Italiano\u202e\u0007"}},
            {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "tags": {"language": "eng"}},
            {"codec_type": "subtitle", "codec_name": "mov_text", "tags": {"language": "eng"}},
            {"codec_type": "subtitle", "codec_name": "dvd_subtitle"},
            {"codec_type": "subtitle", "codec_name": "ass", "tags": {"language": "bad code!"}},
            {"codec_type": "subtitle", "codec_name": "webvtt", "tags": {"title": 5}},
            {"codec_type": "subtitle"},
            {"codec_type": "subtitle", "codec_name": "text"}
          ],
          "format": {"format_name": "matroska,webm", "duration": "5.0"}
        }"#;
    let (_, f) = parse_ffprobe(json, Path::new("/a/film.mkv")).unwrap();
    let t = f.subtitle_tracks.unwrap();
    let kinds: Vec<(u8, TextCodec)> = t.iter().map(|x| (x.ordinal, x.codec)).collect();
    // ordinals count every subtitle stream (they select it with -map 0:s:N)
    assert_eq!(
        kinds,
        [
            (0, TextCodec::Srt),
            (2, TextCodec::MovText),
            (4, TextCodec::Ass),
            (5, TextCodec::WebVtt),
            (7, TextCodec::Text)
        ]
    );
    assert_eq!(t[0].language.as_deref(), Some("ita"));
    assert_eq!(t[0].title.as_deref(), Some("Italiano\u{FFFD}\u{FFFD}"));
    assert_eq!(t[0].label(), "Italian — Italiano\u{FFFD}\u{FFFD}");
    assert_eq!(t[1].label(), "English");
    assert_eq!(t[2].language, None, "bad codes are dropped");
    assert_eq!(t[2].label(), "Track 5");
    // only picture subtitles: none
    let pgs = r#"{"streams": [
            {"codec_type": "video", "codec_name": "h264", "width": 64, "height": 64},
            {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}],
            "format": {"duration": "1"}}"#;
    let (_, f) = parse_ffprobe(pgs, Path::new("/a/b.mkv")).unwrap();
    assert_eq!(f.subtitle_tracks, Some(vec![]));
    // hostile: many tracks, huge titles; never more than the caps (sized so the test
    // itself stays small: 1 000 tracks x 100 KB titles)
    let mut streams = vec![
        serde_json::json!({"codec_type": "video", "codec_name": "h264",
            "width": 64, "height": 64}),
    ];
    for _ in 0..1_000 {
        streams.push(
            serde_json::json!({"codec_type": "subtitle", "codec_name": "subrip",
                "tags": {"title": "x".repeat(100_000), "language": "e".repeat(40)}}),
        );
    }
    let t = subtitle_tracks(&streams);
    assert_eq!(t.len(), MAX_SUBTITLE_TRACKS);
    assert!(
        t.iter()
            .all(|x| x.title.as_ref().unwrap().chars().count() <= MAX_TRACK_TITLE)
    );
    assert!(t.iter().all(|x| x.language.is_none()));
    // tracks of files analysed before 1.2.0 are unknown, not "none"
    let old: MediaFormat = serde_json::from_str(
        r#"{"container":"mp4","vcodec":null,
            "acodec":null,"width":0,"height":0,"fps":null,"bit_rate":null,
            "audio_bit_rate":null,"sample_rate":null,"channels":null}"#,
    )
    .unwrap();
    assert_eq!(old.subtitle_tracks, None);
    assert!(valid_language("pt-BR") && !valid_language("") && !valid_language("a b"));
    let blank = SubtitleTrack {
        ordinal: 0,
        codec: TextCodec::Srt,
        language: Some("und".into()),
        title: Some("  ".into()),
    }
    .sanitised();
    assert_eq!(blank.title, None);
    assert_eq!(blank.label(), "Track 1");
    assert_eq!(
        SubtitleTrack {
            language: Some("xyz".into()),
            ..blank
        }
        .label(),
        "xyz"
    );
}

fn probe_with(side: &str) -> MediaFormat {
    let json = format!(
        r#"{{"streams": [{{"codec_type": "video", "codec_name": "h264", "width": 128,
            "height": 64, "side_data_list": [{side}]}}], "format": {{"duration": "1"}}}}"#
    );
    parse_ffprobe(&json, Path::new("/a/b.mp4")).unwrap().1
}

// covers: REQ-100
#[test]
fn spherical_information_is_recognised_only_for_whole_equirectangular_pictures() {
    let eq = r#"{"side_data_type": "Spherical Mapping", "projection": "equirectangular",
            "yaw": 0, "pitch": 0, "roll": 0}"#;
    assert_eq!(probe_with(eq).spherical, Some(true));
    assert!(probe_with(eq).is_360());
    let cube = r#"{"side_data_type": "Spherical Mapping", "projection": "cubemap"}"#;
    assert_eq!(probe_with(cube).spherical, Some(false));
    let bounded = r#"{"side_data_type": "Spherical Mapping", "projection": "equirectangular",
            "bound_left": 100, "bound_right": 0}"#;
    assert_eq!(probe_with(bounded).spherical, Some(false));
    let zero_bounds = r#"{"side_data_type": "Spherical Mapping", "projection": "equirectangular",
            "bound_left": 0, "bound_top": "0"}"#;
    assert_eq!(probe_with(zero_bounds).spherical, Some(true));
    let stereo = format!(r#"{eq}, {{"side_data_type": "Stereo 3D", "type": "side by side"}}"#);
    assert_eq!(probe_with(&stereo).spherical, Some(false));
    let flat3d = format!(r#"{eq}, {{"side_data_type": "Stereo 3D", "type": "2D"}}"#);
    assert_eq!(probe_with(&flat3d).spherical, Some(true));
    assert_eq!(probe_with("").spherical, Some(false));
    // no side data at all, and audio only
    let (_, plain) = parse_ffprobe(
        r#"{"streams": [{"codec_type": "video", "codec_name": "h264", "width": 2, "height": 2}],
            "format": {"duration": "1"}}"#,
        Path::new("/a/b.mp4"),
    )
    .unwrap();
    assert_eq!(plain.spherical, Some(false));
    let (_, audio) = parse_ffprobe(
        r#"{"streams": [{"codec_type": "audio", "codec_name": "mp3"}],
            "format": {"duration": "1"}}"#,
        Path::new("/a/b.mp3"),
    )
    .unwrap();
    assert!(!audio.is_360());
}

// covers: REQ-100
#[test]
fn only_the_file_decides_and_a_legacy_switch_is_ignored() {
    let f = probe_with("");
    assert!(!f.is_360());
    let g =
        probe_with(r#"{"side_data_type": "Spherical Mapping", "projection": "equirectangular"}"#);
    assert!(g.is_360());
    // a 1.3.0 file with the switch is read, the switch is dropped
    let mut v = serde_json::to_value(&f).unwrap();
    v["treat_as_360"] = true.into();
    let old: MediaFormat = serde_json::from_value(v).unwrap();
    assert!(!old.is_360());
    // audio can never be 360
    let a = MediaFormat {
        spherical: Some(true),
        ..MediaFormat::default()
    };
    assert!(!a.is_360());
    // nothing stored when unset
    let json = serde_json::to_string(&MediaFormat::default()).unwrap();
    assert!(!json.contains("spherical") && !json.contains("treat_as_360"));
}

// covers: REQ-269
#[test]
fn the_initial_view_of_a_spherical_file_is_read_with_range_checks() {
    let v = |yaw: &str| -> Value {
        serde_json::from_str(&format!(
            r#"{{"side_data_list":[{{"side_data_type":"Spherical Mapping",
                "projection":"equirectangular","yaw":{yaw},"pitch":-10.5,"roll":0}}]}}"#
        ))
        .unwrap()
    };
    assert_eq!(spherical_pose(&v("90")), Some([9000, -1050, 0]));
    assert_eq!(spherical_pose(&v("0.0")).map(|p| p[1]), Some(-1050));
    assert_eq!(spherical_pose(&v("1e9")), None, "out of range");
    assert_eq!(spherical_pose(&serde_json::json!({})), None);
    let straight: Value = serde_json::from_str(
        r#"{"side_data_list":[{"side_data_type":"Spherical Mapping","yaw":0,"pitch":0,"roll":0}]}"#,
    )
    .unwrap();
    assert_eq!(spherical_pose(&straight), None, "straight ahead is no pose");
    let f = MediaFormat {
        pose: Some([9000, 0, 0]),
        ..MediaFormat::default()
    };
    assert_eq!(crate::camera::start_camera(f.pose).yaw_cd, 9000);
    assert_eq!(
        crate::camera::start_camera(MediaFormat::default().pose),
        crate::camera::Camera::FRONT
    );
}
