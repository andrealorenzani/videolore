// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The export plan (stream copy or one re-encode pass), the concat list and the audio-only export.

use super::*;

/// Common leading options.
pub(super) fn head() -> Vec<OsString> {
    argv(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"])
}

/// How the export is done.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Concat demuxer with `-c copy`; `concat_list` is the list file content.
    StreamCopy {
        concat_list: String,
        muxer: String,
        faststart: bool,
        /// HEVC in MP4/MOV: tag it `hvc1` for Apple players.
        hevc_tag: bool,
    },
    /// One re-encode pass. `subtitles` is the ASS document to burn in, if any; `track` is
    /// the subtitle stream added next to the picture (REQ-182).
    Reencode {
        graph: Box<Graph>,
        settings: EncodeSettings,
        subtitles: Option<String>,
        track: Option<Box<SubtitleTrack>>,
    },
}

/// The subtitle lines as a separate, switchable stream (REQ-182): the file ffmpeg reads
/// (SRT, or WebVTT for WebM) and the language it is named with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    pub file: &'static str,
    pub content: String,
    /// ISO 639-2 code of the project language (`und` when it is not known).
    pub language: String,
    /// The stream codec for the container (`mov_text`, `srt` or `webvtt`).
    pub codec: &'static str,
}

/// File name of the separate track in the working folder.
pub const TRACK_SRT: &str = "subs-track.srt";
pub const TRACK_VTT: &str = "subs-track.vtt";

impl SubtitleTrack {
    /// The track for `lines` in a container written by `muxer`; `None` for a container
    /// that has no text-subtitle stream here (and when there are no lines).
    pub fn new(
        lines: &[crate::subtitles::ShownLine],
        language: Option<&str>,
        muxer: &str,
    ) -> Option<SubtitleTrack> {
        let (file, content, codec) = match muxer {
            "mp4" | "mov" => (TRACK_SRT, crate::srt::write(lines), "mov_text"),
            "matroska" => (TRACK_SRT, crate::srt::write(lines), "srt"),
            "webm" => (TRACK_VTT, crate::srt::write_vtt(lines), "webvtt"),
            _ => return None,
        };
        if lines.iter().all(|l| l.text.trim().is_empty()) {
            return None;
        }
        let language = language
            .and_then(crate::base::language::iso639_2)
            .unwrap_or("und")
            .to_string();
        Some(SubtitleTrack {
            file,
            content,
            language,
            codec,
        })
    }
}

impl Plan {
    /// The ASS document the export needs in its working folder.
    pub fn subtitles(&self) -> Option<&str> {
        match self {
            Plan::Reencode { subtitles, .. } => subtitles.as_deref(),
            Plan::StreamCopy { .. } => None,
        }
    }

    /// The separate subtitle track of the export, if any.
    pub fn track(&self) -> Option<&SubtitleTrack> {
        match self {
            Plan::Reencode { track, .. } => track.as_deref(),
            Plan::StreamCopy { .. } => None,
        }
    }

    /// The LUT tables the export needs in its working folder.
    pub fn lut_files(&self) -> &[std::sync::Arc<crate::lut::Lut>] {
        match self {
            Plan::Reencode { graph, .. } => &graph.lut_files,
            Plan::StreamCopy { .. } => &[],
        }
    }

    /// The vignette masks the export needs in its working folder.
    pub fn mask_files(&self) -> &[crate::vignette::MaskFiles] {
        match self {
            Plan::Reencode { graph, .. } => &graph.mask_files,
            Plan::StreamCopy { .. } => &[],
        }
    }

    /// The camera command files the export needs in its working folder.
    pub fn command_files(&self) -> &[(String, String)] {
        match self {
            Plan::Reencode { graph, .. } => &graph.command_files,
            Plan::StreamCopy { .. } => &[],
        }
    }

    /// The ambisonic sound the export turns by the camera first (REQ-273).
    pub fn spatial(&self) -> &[crate::spatial::SpatialJob] {
        match self {
            Plan::Reencode { graph, .. } => &graph.spatial,
            Plan::StreamCopy { .. } => &[],
        }
    }
}

/// True when the path contains a control character (line breaks, tabs, …).
pub fn has_control_chars(path: &Path) -> bool {
    path.to_string_lossy().chars().any(char::is_control)
}

/// Quotes a path for a concat list (`'` becomes `'\''`).
pub fn concat_quote(path: &Path) -> String {
    let s = format!("file:{}", path.to_string_lossy());
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Concat-demuxer list for `segs`.
pub fn concat_list(segs: &[Segment]) -> String {
    let mut s = String::from("ffconcat version 1.0\n");
    for seg in segs {
        s.push_str(&format!(
            "file {}\ninpoint {}\noutpoint {}\n",
            concat_quote(&seg.path),
            seg.src_in.ff(),
            seg.src_to().ff()
        ));
    }
    s
}

pub(super) fn hevc_in_mp4(codec: Option<&str>, muxer: &str) -> bool {
    codec == Some("hevc") && matches!(muxer, "mp4" | "mov")
}

/// The ASS document for the subtitles visible from `from` (export geometry), if any.
pub fn subtitles_doc(project: &Project, g: &Geometry, from: Micros) -> Option<String> {
    subtitles_doc_with(project, g, from, true)
}

/// [`subtitles_doc`]; with `burn_lines` false the lines are left out (they go to a separate
/// track, REQ-182) except those fixed to the sphere of a 360 clip, which cannot be a track.
pub fn subtitles_doc_with(
    project: &Project,
    g: &Geometry,
    from: Micros,
    burn_lines: bool,
) -> Option<String> {
    subtitles_doc_ordered(project, g, from, burn_lines, true)
}

/// [`subtitles_doc_with`]; with `ordered` false the order of the effects is ignored and
/// everything is in the one document (a 360 video keeps its sphere: no overlay stage).
pub fn subtitles_doc_ordered(
    project: &Project,
    g: &Geometry,
    from: Micros,
    burn_lines: bool,
    ordered: bool,
) -> Option<String> {
    let mut lines = project.subtitles.project(&project.timeline);
    // a line fixed to the sphere on a 360 clip is burned on the equirectangular picture
    lines.retain(|l| !(l.anchor.is_some() && line_on_sphere(project, l)));
    if !burn_lines {
        lines.clear();
    }
    // the clips whose order the user changed have their own texts and lines (overlay stage)
    let keep = overlay::legacy_windows(project).filter(|_| ordered);
    if keep.is_some() {
        let changed = overlay::changed_ids(project);
        lines.retain(|l| !changed.contains(&l.clip));
    }
    let windows = flat_windows(project);
    let texts = crate::text::project_events_in(
        &project.texts,
        g.width,
        g.height,
        project.timeline.duration(),
        windows.as_deref(),
        keep.as_deref(),
    );
    // texts fixed to the sphere need libass (and the fonts folder) too
    let anchored = windows.is_some()
        && (project.texts.items.iter().any(|t| t.anchor.is_some())
            || project
                .subtitles
                .project(&project.timeline)
                .iter()
                .any(|l| l.anchor.is_some() && line_on_sphere(project, l)));
    if !lines.iter().any(|l| l.end > from) && !texts.iter().any(|e| e.end > from) && !anchored {
        return None;
    }
    Some(ass::document_styled(
        &lines,
        project.subtitles.preset,
        &project.subtitles.style,
        g.width,
        g.height,
        from,
        &texts,
    ))
}

/// How the file of overlap `o`, which starts at timeline time `start`, is drawn by a render
/// that begins at `from` (REQ-327, REQ-328, ADR-243): an animation plays once and is read from
/// where it has got to; a reshaped video fills its box; a file above 1920 x 1080 is halved in
/// a preview.
pub(super) fn overlap_look(
    o: &crate::overlap::Overlap,
    start: Micros,
    from: Micros,
    src: Source,
) -> Look {
    let motion = o.kind == crate::overlap::Kind::Motion;
    Look {
        motion,
        skip: if motion {
            (from - start).max(Micros::ZERO)
        } else {
            Micros::ZERO
        },
        cover: motion && o.reshaped && !o.is_gif(),
        half: matches!(src, Source::Preview { .. }) && o.is_large(),
    }
}

/// The picture items (REQ-287) shown from the timeline position `from` on, placed on a
/// picture of `g`, with their times counted from `from`. A file that is gone stops an export
/// and is left out of a preview.
pub fn picture_overlays(
    project: &Project,
    g: &Geometry,
    from: Micros,
    src: Source,
) -> Result<Vec<PicOverlay>, RenderError> {
    let video_end = project.timeline.duration();
    let keep = overlay::legacy_windows(project);
    let mut out = Vec::new();
    // what is drawn: the picture items, then the overlaps of the clips (REQ-287, REQ-325)
    struct Cand {
        name: String,
        path: PathBuf,
        usable: bool,
        rect: (i32, i32, u32, u32),
        start: Micros,
        end: Micros,
        look: Look,
    }
    let mut cands: Vec<Cand> = Vec::new();
    for t in &project.texts.items {
        let Some(pic) = &t.picture else { continue };
        let path = PathBuf::from(&pic.path);
        cands.push(Cand {
            name: pic.name(),
            usable: crate::picture::usable(&path),
            path,
            rect: pic.rect(t.place, t.width, t.height, (g.width, g.height)),
            start: t.start,
            end: t.end().min(video_end),
            look: Look::default(),
        });
    }
    for (_, c, at, _) in project.timeline.spans() {
        for o in project.timeline.overlaps_of(c.id) {
            let start = at + o.from;
            let path = PathBuf::from(&o.path);
            cands.push(Cand {
                name: o.name(),
                usable: crate::picture::overlay_usable(&path),
                path,
                rect: o.rect((g.width, g.height)),
                start,
                end: (at + o.end()).min(video_end),
                look: overlap_look(o, start, from, src),
            });
        }
    }
    for c in cands {
        let (start, end) = (c.start, c.end);
        if end <= from.max(start) {
            continue;
        }
        // the parts of the item that the overlay stage does not draw, as render times
        let pieces: Vec<(Micros, Micros)> = match &keep {
            None => Vec::new(),
            Some(ws) => {
                let own = [(start.max(from), end)];
                let parts = crate::text::intersect(&own, ws);
                if parts.is_empty() {
                    continue;
                }
                if parts == own {
                    Vec::new()
                } else {
                    parts
                        .into_iter()
                        .map(|(a, b)| (a - from, b - from))
                        .collect()
                }
            }
        };
        if !c.usable {
            if matches!(src, Source::Preview { .. }) {
                continue;
            }
            return Err(RenderError::Picture(c.name));
        }
        let (x, y, w, h) = c.rect;
        out.push(PicOverlay {
            path: c.path,
            x,
            y,
            w,
            h,
            start: (start - from).max(Micros::ZERO),
            end: end - from,
            pieces,
            look: c.look,
        });
    }
    Ok(out)
}

/// Decides between stream copy and re-encode. `is_keyframe(media, t)` is only consulted
/// when the formats are identical and there are no effects (fades, music, subtitles,
/// video volume change). Always reads the original files (never proxies).
pub fn plan_export(
    project: &Project,
    encoders: &std::collections::BTreeSet<String>,
    is_keyframe: impl FnMut(&MediaItem, Micros) -> bool,
) -> Result<Plan, RenderError> {
    plan_export_mode(project, encoders, ExportMode::Automatic, is_keyframe)
}

/// [`plan_export`] for a chosen [`ExportMode`]. A 360 video keeps every clip as the whole
/// sphere (no camera view, the output has the size of the 360 clips) and needs all clips
/// to be 360°.
pub fn plan_export_mode(
    project: &Project,
    encoders: &std::collections::BTreeSet<String>,
    mode: ExportMode,
    is_keyframe: impl FnMut(&MediaItem, Micros) -> bool,
) -> Result<Plan, RenderError> {
    plan_export_choice(
        project,
        encoders,
        mode,
        &format::FormatChoice::default(),
        is_keyframe,
    )
}

/// [`plan_export_mode`] with the format choices of the Export dialog (REQ-120, REQ-121).
/// A video preset replaces the automatic format (not for a 360 video, which keeps its
/// own size); any chosen format, and any clip with Clean audio, forces a re-encode.
pub fn plan_export_choice(
    project: &Project,
    encoders: &std::collections::BTreeSet<String>,
    mode: ExportMode,
    choice: &format::FormatChoice,
    mut is_keyframe: impl FnMut(&MediaItem, Micros) -> bool,
) -> Result<Plan, RenderError> {
    let sphere = mode == ExportMode::Sphere360;
    let mut segs = segments(project, Micros::ZERO, Source::Export)?;
    let media = timeline_media(project)?;
    if sphere {
        if media.iter().any(|m| !m.format.is_360()) {
            return Err(RenderError::MixedSphere);
        }
        // no camera: the picture stays equirectangular; no frame effects (REQ-131)
        for s in &mut segs {
            s.sphere = None;
            s.turn_sphere = true;
            // a 360 video keeps its sound as recorded: the viewer's player turns it (REQ-273)
            s.spatial = None;
            s.frame = None;
        }
    }
    let owned: Vec<MediaFormat> = media
        .iter()
        .map(|m| {
            if sphere {
                m.format.clone()
            } else {
                effective_format(m)
            }
        })
        .collect();
    let formats: Vec<&MediaFormat> = owned.iter().collect();
    let chosen = format::choose_output(&formats).ok_or(RenderError::Empty)?;
    let mut settings = format::encode_settings(&chosen, encoders);
    let preset = choice.video.filter(|_| !sphere);
    if let Some(i) = preset {
        settings = format::preset_settings(i, encoders).ok_or(RenderError::NoEncoder)?;
    }
    if let Some(enc) = choice.audio.encoder() {
        if !encoders.contains(enc) {
            return Err(RenderError::NoEncoder);
        }
        settings.aencoder = enc.into();
    }
    let intermediate = mode == ExportMode::Intermediate;
    if intermediate {
        settings =
            format::intermediate_settings(&chosen, encoders).ok_or(RenderError::NoEncoder)?;
    }
    if !sphere {
        // the frame of Change aspect is the output size (REQ-125)
        (settings.width, settings.height) = frame::frame_size(
            (settings.width, settings.height),
            project.timeline.frame_aspect.as_ref(),
        );
    }
    let geometry = Geometry::of(&settings);
    let all_lines = project.subtitles.project(&project.timeline);
    // "As subtitle track" never draws the lines, whatever the Export dialog says (REQ-337)
    let as_track = project.subtitles.preset == crate::subtitles::Preset::AsTrack;
    let track = (choice.subtitles == format::SubtitleMode::Separate || as_track)
        .then(|| {
            let track_lines: Vec<_> = all_lines
                .iter()
                .filter(|l| !(l.anchor.is_some() && line_on_sphere(project, l)))
                .cloned()
                .collect();
            SubtitleTrack::new(
                &track_lines,
                project.subtitles.language.as_deref(),
                &settings.muxer,
            )
        })
        .flatten()
        .map(Box::new);
    let burn = track.is_none() && !as_track;
    let subtitles = subtitles_doc_ordered(project, &geometry, Micros::ZERO, burn, !sphere);
    let bed = music_bed(project, Micros::ZERO)?;
    if !sphere {
        overlay::attach(
            project,
            &mut segs,
            &geometry,
            Micros::ZERO,
            Source::Export,
            burn,
            true,
        )?;
    }
    // a 360 video keeps the whole sphere: a flat picture does not belong on it
    let pics = if sphere {
        Vec::new()
    } else {
        picture_overlays(project, &geometry, Micros::ZERO, Source::Export)?
    };
    let separate = !intermediate && has_separate_track(project);
    if separate && !holds_several_audio(&settings.muxer) {
        return Err(RenderError::SeparateTracks(settings.muxer));
    }
    let no_effects = !intermediate
        && !project.timeline.any_bullet()
        && !project.timeline.any_added_track()
        && !project.timeline.has_any_fade()
        && (sphere || !project.timeline.has_frame_effect())
        && preset.is_none()
        && choice.audio == format::AudioChoice::Same
        && !project.timeline.any_clean_audio()
        && !project.timeline.any_lut()
        && !project.timeline.any_vignette()
        && project.timeline.clips.iter().all(|c| !c.has_volume())
        && project.timeline.clips.iter().all(|c| c.audio_track == 0)
        && !project.timeline.any_volume_keys()
        && !project.timeline.any_speed()
        && pics.is_empty()
        && segs.iter().all(|s| s.overlay.is_empty())
        && bed.is_none()
        && subtitles.is_none()
        && track.is_none()
        && project.mix.video_neutral()
        && (sphere || media.iter().all(|m| !m.format.is_360()));
    // A file name with a line break or other control character could add lines to the
    // concat list: such projects are always re-encoded (inputs are then plain arguments).
    let safe_names = segs.iter().all(|s| !has_control_chars(&s.path));
    if format::all_identical(&formats) && no_effects && safe_names {
        let keyframes_ok = project
            .timeline
            .clips
            .iter()
            .zip(&media)
            .all(|(c, m)| c.src_in == Micros::ZERO || is_keyframe(m, c.src_in));
        if keyframes_ok {
            let (muxer, faststart) = match chosen.container.as_str() {
                "mov" => ("mov", true),
                "matroska" => ("matroska", false),
                "webm" => ("webm", false),
                "mp4" => ("mp4", true),
                _ => (settings.muxer.as_str(), settings.faststart),
            };
            return Ok(Plan::StreamCopy {
                concat_list: concat_list(&segs),
                muxer: muxer.to_string(),
                faststart,
                hevc_tag: hevc_in_mp4(chosen.vcodec.as_deref(), muxer),
            });
        }
    }
    let mut graph = build_graph_with(
        &segs,
        bed.as_ref(),
        &GraphSpec {
            video: true,
            audio: true,
            pix_fmt: "yuv420p",
            geometry,
            subtitles: subtitles.is_some(),
            mix: project.mix,
            camera_updates: crate::camera::EXPORT_UPDATES_PER_SECOND,
            separate,
        },
        &pics,
    );
    name_separate_tracks(project, &mut graph.separate);
    Ok(Plan::Reencode {
        graph: Box::new(graph),
        settings,
        subtitles,
        track,
    })
}

/// True when any clip with sound writes a track on its own (REQ-387).
pub fn has_separate_track(project: &Project) -> bool {
    project.timeline.clips.iter().any(|c| {
        c.added_tracks.iter().any(|t| t.separate)
            && project.media(c.media).is_some_and(|m| m.format.has_audio())
    })
}

/// The containers that hold several audio streams: MP4 (and M4A), MOV, MKV and WebM.
fn holds_several_audio(muxer: &str) -> bool {
    matches!(muxer, "mp4" | "mov" | "matroska" | "webm" | "ipod")
}

/// Gives every separate track the language and title of its source, from the first clip of
/// the timeline that writes it.
fn name_separate_tracks(project: &Project, tracks: &mut [SeparateTrack]) {
    for t in tracks {
        let source = project
            .timeline
            .clips
            .iter()
            .filter(|c| c.added_tracks.get(t.ordinal).is_some_and(|a| a.separate))
            .filter_map(|c| project.media(c.media))
            .find_map(|m| {
                m.format
                    .audio_tracks
                    .as_ref()?
                    .iter()
                    .find(|a| a.ordinal == t.ordinal)
            });
        if let Some(a) = source {
            if let Some(l) = &a.language {
                t.language = crate::base::language::iso639_2(l).unwrap_or(l).to_string();
            }
            t.title = a.title.clone().unwrap_or_default();
        }
    }
}

/// The ffmpeg options that map the separate tracks after the main sound (stream 0 of the
/// audio streams) with their language and title.
pub(super) fn separate_maps(tracks: &[SeparateTrack]) -> Vec<OsString> {
    let mut a = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        let stream = format!("-metadata:s:a:{}", n + 1);
        a.extend(argv([
            "-map".to_string(),
            format!("[outs{n}]"),
            stream.clone(),
            format!("language={}", t.language),
        ]));
        if !t.title.is_empty() {
            a.extend(argv([stream, format!("title={}", t.title)]));
        }
    }
    a
}

/// An export of the sound only (REQ-119): the audio graph of the whole timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlan {
    pub graph: Graph,
    pub settings: EncodeSettings,
}

/// The plan of "Only audio": video sound (with volumes and Clean audio) and music of the
/// whole timeline, in the audio format `audio` (`Same` makes AAC).
pub fn plan_audio_only(
    project: &Project,
    encoders: &std::collections::BTreeSet<String>,
    audio: format::AudioChoice,
) -> Result<AudioPlan, RenderError> {
    let settings = format::audio_only_settings(audio, encoders).ok_or(RenderError::NoEncoder)?;
    let segs = segments(project, Micros::ZERO, Source::Export)?;
    let bed = music_bed(project, Micros::ZERO)?;
    let separate = has_separate_track(project);
    if separate && !holds_several_audio(&settings.muxer) {
        return Err(RenderError::SeparateTracks(settings.muxer));
    }
    let mut graph = build_graph(
        &segs,
        bed.as_ref(),
        &GraphSpec {
            video: false,
            audio: true,
            pix_fmt: "yuv420p",
            geometry: Geometry::of(&settings),
            subtitles: false,
            mix: project.mix,
            camera_updates: 0,
            separate,
        },
    );
    name_separate_tracks(project, &mut graph.separate);
    Ok(AudioPlan { graph, settings })
}

/// The ffmpeg argv of an audio-only export (no video is decoded or written).
pub fn audio_export_args(
    plan: &AudioPlan,
    paths: &ExportPaths<'_>,
    version: FfVersion,
    threads: Option<u32>,
) -> io::Result<Vec<OsString>> {
    let s = &plan.settings;
    let mut a = head();
    match threads {
        Some(t) => {
            a.extend(argv(["-filter_complex_threads".to_string(), t.to_string()]));
            a.extend(threaded_inputs(input_args(&plan.graph.inputs), t));
        }
        None => a.extend(input_args(&plan.graph.inputs)),
    }
    a.extend(filter_graph_args(
        &plan.graph.graph,
        version,
        paths.graph_script,
    )?);
    a.extend(argv(["-map", "[outa]"]));
    a.extend(separate_maps(&plan.graph.separate));
    a.extend(argv(["-vn", "-c:a", &s.aencoder]));
    if let Some(br) = s.audio_bitrate {
        a.extend(argv(["-b:a".to_string(), br.to_string()]));
    }
    a.extend(argv(["-ar".to_string(), SAMPLE_RATE.to_string()]));
    if let Some(t) = threads {
        a.extend(argv(["-threads".to_string(), t.to_string()]));
    }
    a.extend(argv(["-f", s.muxer.as_str()]));
    a.extend(argv(["-progress", "pipe:1", "-nostats"]));
    a.push(file_arg(paths.output));
    Ok(a)
}
