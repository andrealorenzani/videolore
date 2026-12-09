# Roadmap

Open items after version 4.1.0, most valuable and urgent first. Each band says why it comes there; each item says where it came from. Delivered items are removed (see the [changelog](changelog.md)). Suggested versions and batches: [roadmap tasks](roadmap_tasks.md).

## Priority 1 — Release checks and release notes
Why first: the 3.3.0 installers have not run on real systems, and several releases need notes that users must read.
- **ffmpeg pin may disappear** — the FFmpeg 9.1 pin of 2026-11-30 (Linux, Windows and macOS) can be removed by its provider; the next pin must again be a month-end build, and a project-held copy remains an option. (source: 4.0.1, architecture part; REQ-402 pin)
- **Native builds of 3.3.x** — the Windows and macOS executables and installers of 3.3.x have never been built on native CI runners; run the Build job on GitHub by hand before the next release. (source: 3.3.1)
- **Manual checks 51 to 57 of 3.3.0 (high priority, open)** — reverse bullet time on a real 360 file, cross dissolve and fade colour by eye, added tracks in a player, one installer on each system (three programs chosen), uninstall keeps projects and recordings, Linux installer first run. Andrea released 3.3.1 without running them (decision of 2026-11-30); run them on the built software and record the results in the verification document. (source: 3.3.0; owner decision 2026-11-30)
- **Manual checks 42 to 50 of 3.2.0** — the ruler and pointer line, picture strips, the import popup, the playlist menu, the screenshot on each system, the recorder noise by ear, sync by ear, the effect on music, and strip responsiveness on a slow computer. Not a blocker. (source: 3.2.0)
- **Manual checks 36 and 37 of 3.1.0** — the player's audio menu on a real two-track file, and the subtitle track switch-off in a real player. Not a blocker. (source: 3.1.0)
- **Manual checks of 2.0.4** — screen readers, the player under "Open with" on Windows, two-screen window places, clip speed by ear, picture items, 360 arrows, camera paths, player picture subtitles. Not a blocker. (source: 2.0.4)
- **Maintainer measurements for 2.0.3** — Balanced and Most accurate levels; installed font cost; font names on three systems (REQ-165). (source: 2.0.3)
- **Accuracy target of reused subtitles (REQ-177)** — decide: a larger speech model, or keep the target open. See Priority 4. (source: 2.0.3, decision)
- **Faster on integrated graphics (REQ-315)** — about 9% quicker against 20%; accept or keep the target. (source: 2.2.0, decision)
- **Second speech clip for REQ-177** — the maintainer records and commits `tests/fixtures/align/second-clip-30s.wav` with its transcript. (source: 2.2.0, user action)
- **Player builds on real systems** — Windows and macOS builds and installers run once. (source: 1.6.0)
- **Format 8 refusal by 1.5.x** — open a 1.6.0 project that uses a LUT with the real 1.5.0 build; it must be refused and left untouched. (source: 1.6.0)
- **Clean audio and MP3 by ear** — `afftdn` and `libmp3lame` on the bundled ffmpeg 9.x. (source: 1.4.0)
- **Windows and macOS test runs with the pinned ffmpeg** — the full suite ran on Linux only at 3.2.0; integration tests run on Linux in CI only. (source: 2.0.2, 3.2.0)
- **Moving-camera export cost on the bundled ffmpeg** — measured on 9.0.2 at 2.0.2; measure again on 9.1. (source: 2.0.2)
- **Measurements of 3.1.0 after the build** — time of the second-audio-track decode (T2) for a non-first track; proxy size per audio track; blurred fill pixels; Enlarge word baseline within 2 %. (source: 3.1.0 architecture)
- **Measure the 3.2.0 editor and player features** — import time of a project as media through the app, real footage, picture strips on a slow computer, the 200 ms frame target of the strips, the screenshot on Windows, macOS and Linux. (source: 3.2.0, measurements not made)
- **Release notes of 2.2.0 and 2.3.0** — project formats 13 and 14, and the removed whole-video popup and Crop. (source: 2.2.0, 2.3.0)
- **Release notes of 3.1.0** — projects saved by 3.1.0 open only in 3.1.0 or later; projects with Enlarge word look different after the upgrade (words move from the base); the blurred fill is fixed; "As subtitle track" differs between preview and export. (source: 3.1.0)
- **Release notes of 3.2.0** — 3.1.x and older cannot open projects saved by 3.2.0 (format 16); a project imported as media follows its source only when it is reopened; the playlist total shows dashes until every length is known; the recorder loses the last 25 ms of sound. (source: 3.2.0)
- **Release notes of 3.3.0** — projects saved by 3.3.0 (format 17) open only in 3.3.0 or later; the per-program download links are replaced by the installers; mixed tracks can clip; a player may play only the first audio stream, so a separate track can be missed; a cross dissolve shortens the timeline. (source: 3.3.0 risks R-IN3, R-MX1, R-MX2, R-CD1)
- **Time-limit tests on a loaded machine** — the v22 blurred fill cost test (REQ-314) and the hw real hardware check (REQ-061) failed in the 2026-12-01 verification run on a loaded machine and pass when run alone; give them a load-independent check or a wider limit. (source: 3.3.1, verification run 2026-12-01)
- **Release process check** — run one release and review the consolidation. (source: 1.6.3)

## Priority 2 — Installation and platforms
Why: the one installer of 3.3.0 is the first thing a user meets; it leaves old installs behind and has gaps on macOS and Linux; platform gaps add friction.
- **Old per-program installs not removed** — the one installer leaves the per-program installs of earlier versions in place. (source: 3.3.0)
- **macOS shared ffmpeg after the Trash** — the shared ffmpeg stays after the programs are dragged to the Trash. (source: 3.3.0)
- **Linux installer and XDG_DATA_HOME** — the Linux installer ignores XDG_DATA_HOME. (source: 3.3.0)
- **Shared ffmpeg lookup order** — check the lookup order of the shared ffmpeg folder on each platform at verification. (source: 3.3.0 architecture, measurements not made)
- **glibc limit for the Linux setup executable** — the packaging script does not check the glibc limit for the Linux videolore-setup executable. (source: 3.3.1)
- **Broken pipe in the ffmpeg version check** — `ffmpeg -version | head -1` can fail under pipefail with a broken pipe. (source: 3.3.1)
- **Quit item in the macOS menu.** (source: 2.0.4)
- **Drag and drop on Linux Wayland** — enable when the library reports drops; it does not work in Wayland sessions now. (source: 1.1.0)
- **Idle heartbeat for the one-window lock.** (source: 2.0.4)
- **Detection during installation** — open question. (source: 0.3.0)
- **Builds of 1.2.0 on real systems** — macOS and Windows. (source: 1.2.0)
- **Other systems** — Intel Macs, ARM Windows and Linux are not built. (source: 0.4.0)
- **Legal review of source offers** — by a lawyer (Andrea's check). (source: 0.2.0)
- **Notices after every version bump.** (source: 2.0.2)
- **Player notice file version line** — decide whether to leave it out. (source: 2.0.1)
- **Installer with four programs, checked by hand** — the installer now offers the LUT generator too; check its names and text on each system, and its Windows and macOS packages (the NSIS script is not compiled yet). (source: 4.0.1, REQ-401 and architecture part)
- **Installer size** — the size increase of the fourth program is not measured. (source: 4.0.1)
- **LUT generator window on a real display** — check the window on a real screen, in each system's own packaging. (source: 4.0.1, not verified on real hardware)
- **winit 0.31** — upgrade the window library when 0.31 is stable. (source: 4.1.0, postponed from the 4.1.0 request)
- **Real-display and installed-program checks** — the 4.1.0 round trip and timer were not tried on a real display or between installed programs on the three systems; macOS app bundles may not find each other. (source: 4.1.0, known limitation)

## Priority 3 — Text on the picture
Why: captions and titles are what social creators put on a video most often.
- **Migrated text sizes** — 1.3.0 texts take the best-fit size on opening; offer the old size only if asked. (source: 1.4.0)
- **Text and picture moves** — texts keep their place when the picture moves and may end past the edge; follow the picture or warn. A text dragged past a picture edge is cut in the preview and the export today. (source: 1.5.0)
- **Text that follows video edits** — still true at 3.3.1: text items keep their timeline time when the video is edited, as music does (REQ-043); a cross dissolve moves clips but not texts. Decide whether texts should follow the video. (source: 1.3.0; checked at 3.3.1)
- **Text in the .srt file** — decide whether text items are written to it; today the .srt has no positions and no text items. (source: 1.3.0)
- **Longer text times** — a time to live above 24 hours is refused on opening; raise the limit if needed. (source: 1.3.0)
- **Font scan repaint** — repaint when a font scan ends after a project opens. (source: 2.0.3)
- **CJK measuring font** — box widths of CJK text are approximate. (source: 1.2.0)
- **Subtitle font copy and padding on macOS and Windows** — check by hand with the font names (REQ-165). (source: 2.0.3)

## Priority 4 — Subtitle accuracy and subtitle features
Why: automatic subtitles are a core promise; the accuracy target is not met.
- **Meet the accuracy target (REQ-177)** — 82% of words matched and 0.48 s average start error, against 90% and 0.3 s; then re-enable the strict test. (source: 1.2.0, 2.2.0)
- **Pace-aware method for continuous speech** — the speech-region method reached 43%; judge a new method on the second clip. (source: 2.2.0)
- **Five-minute real-speech test (REQ-178)** — on a real five-minute clip. (source: 2.0.3)
- **Gated alignment test on CI's versions** — confirm with the ffmpeg and fixture CI uses. (source: 1.2.0)
- **Larger speech levels** — measure speed and memory of Balanced and Most accurate. (source: 0.3.0)
- **Replaced files** — re-check the track list of a file replaced on disk. (source: 1.2.0)
- **Editor preview of "As subtitle track"** — the preview draws the Classic look, not the chosen style; the track in the export has no styling. (source: 3.1.0)
- **Style-preserving ASS track for "As subtitle track"** — the exported track keeps the subtitle style instead of plain text. (source: 3.1.0, REQ-337 limit)
- **Subtitle fonts for other scripts** — CJK and other scripts use installed fonts, and subtitles in scripts other than Latin, Greek and Cyrillic are not fully supported; bundled fonts need a licence check. (source: 0.2.0, 2.0.4)
- **Enlarge word and Typewriter in subtitle files** — decide whether a format can carry them, and draw them inside the "As subtitle track" track. Today `.srt`, `.vtt` and `.ass` keep plain text and times. (source: 2.1.0, 3.1.0)
- **Text from picture-based tracks** — OCR of DVD, Blu-ray and DVB subtitles. (source: 1.2.0)
- **Style per line or clip; custom style editor; translation; other speech models.** (source: 1.2.0)
- **Typewriter caret and typing sound** — add if users ask. (source: 2.1.0)
- **Preview cache key for Typewriter** — the cache follows the word, not each letter. (source: 2.1.0)

## Priority 5 — Editing, timeline and imported projects
Why: these save time on every edit and protect the user's work.
- **Keyframe popup usability** — hard to pick keyframes in the small Scale and Move popup. (source: 1.5.0)
- **Undo steps lost when a media file is removed.** (source: 1.1.0)
- **Multi-selection lost** — report a way to trigger it. (source: 1.3.0)
- **Sub-second ruler labels.** (source: 1.2.0)
- **Project as media follows its source on reopen** — a project imported as media is rendered once to a private intermediate file; later changes to the source project reach it only when the importing project is reopened. (source: 3.2.0, known limitation)
- **Cleanup and retry of project as media** — old videos in the imports folder are never deleted; a cancelled rebuild has no retry until the project is reopened; the source check runs on the window thread and every open re-reads the sources. (source: 3.2.0, known limitations)
- **Limits and cost of project as media** — 96 MiB per project file and 64 projects per import are fixed limits; the second encode uses about 84 MB of disk and 21 s per source minute, measured on a synthetic clip; decide the limits and the cost on real projects. (source: 3.2.0, measured)

## Priority 6 — Export speed and hardware
Why: export time is what users wait for; hardware is measured on one system only.
- **Make Faster really faster on integrated graphics** — cheaper check or a target per kind of graphics; about 9% quicker on one measured Intel computer against 20%; files may be a little larger. (source: 0.4.0, 2.2.0; REQ-206, REQ-315)
- **Decode and upload speed of hardware export** — about 7.5 s of an 11 s export on the reference project. (source: 2.2.0)
- **Busy computer and hardware check** — skip a candidate that times out twice; tell busy from hanging; an inconclusive check is repeated once in the background. (source: 0.4.2)
- **Export speed for 4K and HEVC presets.** (source: 1.4.0)
- **Export speed of large frames** — the longer side is capped at 4096 px and frames above it are slow (time not measured); decide a limit or a warning. (source: 1.5.0)
- **Export time of blurred fill** — measure on real material. (source: 1.5.0)
- **Playback of a blurred fill and Scale in the preview** — render only the changed part. (source: 1.5.0, 2.2.0)
- **Clean audio cost in the preview** — measure on weak computers. (source: 1.4.0)
- **Cost of non-default orders** — such clips are built step by step; measure and tune. (source: 2.2.0)
- **Verify hardware export on every system** — Windows (NVIDIA, Intel, AMD), Linux (NVIDIA, AMD), macOS (Apple); verified on real hardware only on Linux with Intel integrated graphics. (source: 0.4.0)
- **Ubuntu 24.04 with the included ffmpeg** — libva 2.20 against 2.21, so hardware is skipped; an ffmpeg build or compatible libva. Fedora needs the RPM Fusion "freeworld" drivers. (source: 0.4.0)
- **Intel HEVC hardware** — the normal method makes those files; broken on the tested driver; revisit. (source: 0.4.0)
- **Choose the graphics card** — NVIDIA is always preferred; the card cannot be chosen. (source: 0.4.0)
- **Hardware check of 360 export with texts, and of frame effects.** (source: 1.3.0, 1.5.0)
- **Alpha in hardware decoders** — MOV with alpha and GIF transparency may be decoded opaque by hardware; the software path is used where alpha is dropped; check on real graphics. (source: 2.3.0, R1)

## Priority 7 — Overlap media and picture items
Why: overlaps are new in 2.3.0; their limits show in real use.
- **Memory and time of large overlay files** — a 4000 x 4000 PNG peaks at about 830 MB; a still is decoded again for every frame (a 4 s still takes about 5 s to export). (source: 2.3.0)
- **Full-size preview of large overlays** — files above 1920 x 1080 are drawn at half size. (source: 2.3.0)
- **Drawn handles on the overlap box.** (source: 2.3.0)
- **Sound of MOV overlaps** — decide whether it plays with the clip; today it does not. (source: 2.3.0)
- **Number of overlaps per clip** — decide whether a limit is needed; several per clip are allowed today. (source: 2.3.0)
- **Overlap lane zoom.** (source: 2.3.0)
- **Re-probe MOV overlays when used** — a MOV is measured when added, not at each use. (source: 2.3.0)
- **Split keeps overlaps per half** — check that users expect it. (source: 2.3.0)
- **Overlay keyframes and rotation** — format change, only if asked. (source: 2.3.0)
- **Default place of new picture rows** — revisit with users. (source: 2.2.0, 2.3.0)
- **Picture item limits** — the other planned limits (20 items, 8 MiB per file) are not built; only the 16 MP limit of PNG is; decide. (source: 2.0.4, 2.2.0)
- **Removal of old picture items** — remove the old kind in a later format change. (source: 2.3.0)
- **Overlap in 360 export** — overlaps and PNG picture items are not drawn in a 360 export; decide. (source: 2.3.0)

## Priority 8 — Screen recorder
Why: the options left out of the screen recorder of 3.1.2, and its checks on real systems; each needs its own design and measurements.
- **Recorder under load on FFmpeg 9.1** — the recorder with the 9.1 pin is not verified under real load; source builds with an older ffmpeg record with a small default queue. (source: 4.0.1)
- **Real-system checks of the recorder** — manual checks 38 to 41 of 3.1.2 on Windows, macOS 14.6 or later and Linux; the launch on macOS 11 to 14.5. (source: 3.1.2, not verified on real hardware)
- **Measure the recorder on Windows and macOS** — picture and sound offset at the start, performance at 1080p30, 4K30 and 1080p60 (not real time measured yet), start time and installer sizes. (source: 3.1.2, measurements not made)
- **Native Wayland recording** — the first version needs X11 or XWayland and refuses native Wayland with a message; add it when a portal or capture route is chosen. (source: 3.1.2, Linux session decision)
- **Region and window capture** — the first version records a whole screen only. (source: 3.1.2, postponed from the screen recorder request)
- **Pause and resume** — stop and start a recording without losing the file. (source: 3.1.2, postponed from the screen recorder request)
- **Hotkeys** — start and stop the recording from the keyboard while another program has focus. (source: 3.1.2, postponed from the screen recorder request)
- **Choice of sound source or separate tracks** — pick the microphone and the computer sound, or record them as separate tracks; today they are mixed into one track. (source: 3.1.2, postponed from the screen recorder request)
- **Level control** — a volume control or meter for each sound source. (source: 3.1.2, postponed from the screen recorder request)
- **Hardware encoders for the recorder** — use the graphics or system encoders where available, with measurements against the software encoder. (source: 3.1.2, postponed from the screen recorder plan)
- **Wait for the macOS system-audio permission** — Start does not yet wait for macOS's answer to the computer-sound permission, as it does for the microphone question; the first recording may be silent. (source: 3.1.2, macOS sound check)
- **Faster Start** — the sound sources are opened twice, once by the checks and again by the recording process, so a few seconds pass between Start and the recording. (source: 3.1.2, Start checks)
- **Linux default-source check when ffmpeg marks none** — when ffmpeg's list marks no default source, the monitor check only probes the default. (source: 3.1.2, Linux sound check)
- **Crash keeps almost everything** — a recording killed by a crash keeps all but about the last second. (source: 3.1.2)
- **Automated capture test for Windows and macOS** — the real-recording test runs on Linux only (X11 with PulseAudio). (source: 3.1.2, test coverage)
- **Echo cancellation for the recorder** — computer sound that the microphone picks up from the speakers is recorded twice, because the recorder has no echo cancellation. (source: 3.2.0, open risk)
- **Manual Linux microphone check of the noise reduction** — the 3.2.0 noise reduction was designed from the capture gain and has not been checked on a real Linux microphone; its effect on music is not measured, and a filter on the microphone alone is the fallback if computer sound is hurt. (source: 3.2.0, verification not made)
- **Last 25 ms of recorded sound lost** — the recorder loses the last 25 ms of sound when a recording stops (filter delay). (source: 3.2.0, known limitation)

## Priority 9 — Audio tracks, music and transitions
Why: the 3.3.0 tracks and cross dissolve change the sound and the timeline of every export that uses them; their limits show in real use.
- **Limiter for mixed tracks** — mixed tracks can clip; users set each volume today and no limiter is built. (source: 3.3.0 product risk)
- **Items placed by absolute time** — music and texts not on a clip keep their time when a cross dissolve moves clips earlier, so music may overlap a moved clip. (source: 3.3.0 architecture, known limitation)
- **Several audio tracks mixed into one export output** — today one audio track is chosen per clip (REQ-340). (source: 3.1.0)
- **Lossless export of a non-first audio track** — copy the chosen track without re-encoding (stream copy). (source: 3.1.0 architecture)
- **Remember the Subtitles popup audio track per clip** — the popup asks again each time today; keeping it needs stored state in the project (format change). (source: 3.1.0 architecture, 3.1.0 accepted deviation)
- **WebM with two audio streams** — check it in real players when separate tracks are exported. (source: 3.3.0 architecture, measurements not made)
- **Assumptions to confirm** — bullet-time lengths are source footage (A-3.3-2), the added-track volume law (A-3.3-3), the per-program zips and the Linux AppImage and tar.gz (A-3.3-5), and the macOS .pkg installing to /Applications (A-3.3-6). (source: 3.3.0 product assumptions)

## Priority 10 — Effects, frame and LUT
Why: each new effect is new scope with its own requirements; LUT work must keep the colours the user expects.
- **Clean audio on quiet speech** — loss of up to about 2.5 dB at full strength on quiet speech (about -32 dB); decide the default. (source: 1.4.0)
- **Keyframes for text and other effects** — the text and subtitle shadow is one fixed distance and colour and cannot change over time. (source: 1.5.0, 2.1.0)
- **More effect types and stickers or shapes.** (source: 1.1.0, 1.2.6)
- **Remove several whole-video copies at once.** (source: 2.2.0)
- **Per-line order in the Applied effects widget** — the subtitle lines of a clip are one row today. (source: 2.1.0)
- **Copy the order of effects between clips.** (source: 2.2.0)
- **Audio fades after the sound group** — confirm with users. (source: 2.2.0)
- **Double-click on a clip that already has the LUT** — keep its settings or ask; today nothing changes and a message says so. (source: 1.6.1)
- **Time-based LUT progress** — the start progress is an estimate. (source: 2.2.0)
- **Colour management for LUTs.** (source: 1.6.0)
- **LUT still loading when a project closes** — the status bar shows an error; cancel the read on close. (source: 2.1.0)
- **Find the LUT file in the background.** (source: 2.1.0)
- **Apply LUT cost** — measure with 33- and 65-point LUTs. (source: 1.6.0)
- **Exact conversion of combined Scale and Move** — only if a user reports a changed old project. (source: 1.6.1)
- **Effects section scrolls at 800 px** — at 800 px of window height only 11 rows fit, so it scrolls. (source: 3.1.0)
- **LUT generator quality beyond a moderate look** — the exported LUT is shown to match the preview within 1.79 levels at a moderate setting (65 points) and 3.26 levels (33 points); strong settings and clipped colours are not measured. A `.3dl` export is refused for a very dark table. (source: 4.0.1, REQ-400 measurement)
- **LUT generator: `.3dl` and `.csp` in other programs** — confirm the written layout in other programs, not only against the project's own reader. (source: 4.0.1, architecture part)
- **LUT generator: pair mode colours outside the pair** — colours that the original and modified picture do not show are estimated; measure how far such estimates are off. (source: 4.0.1, architecture part)
- **LUT generator: 16-bit PNG** — a 16-bit PNG is reduced to 8 bits. (source: 4.0.1)
- **LUT generator: later scope** — drag and drop of pictures, a settings file or remembered settings, cancel of a running worker, its own icon (it shares the videolore icon today), splash picture in the generator, `.cube` file association, 1D LUTs, HALD, colour management, curves, levels and masks. (source: 4.0.1, architecture part)
- **Timer longer than 2 h** — the timer effect does not cover a time longer than 2 h. (source: 4.1.0, postponed from the 4.1.0 request)


- **LUT in a second editor window** — a second editor window does not receive LUTs from the LUT generator. (source: 4.1.0, known limitation)
- **Cleaning old received LUTs** — nothing removes old LUTs received from the LUT generator from the per-user data folder. (source: 4.1.0, known limitation)

## Priority 11 — 360 video and reverse bullet time
Why: a niche with known, bounded gaps; bullet time is new in 3.3.0 and its export is slow.
- **Bullet-time export speed** — a 4 s turn takes 67 s to export at 3840 x 1920 (5.4 s for the comparison); a cheaper method for horizontal turns is not built, and the whole clip passes through the 360 filter. (source: 3.3.0 measurement)
- **Fast bullet-time turn** — a fast turn steps visibly; smoother steps are not built. (source: 3.3.0 manual check)
- **Bullet-time measurements** — check the v360 pitch over the top, the cost of a turn in the 360 export, and that a 0.5 s turn at 30 fps steps 24 degrees per frame is acceptable. (source: 3.3.0 architecture, measurements not made)
- **Faster 360 and moving-camera export** — about a third of real time; measure on 8K x 4K. (source: 1.2.6, 1.3.0)
- **GPU or SIMD path for reprojection** — if the 8K target of REQ-104 is missed. (source: 1.2.6)
- **Instant look-around** — a quick view if dragging feels slow. (source: 1.2.6)
- **Roll in the spatial sound (REQ-273).** (source: 2.0.4)
- **Four-channel 360 sound order** — assumed ambisonic channel order; check. (source: 2.0.4, D61)
- **Spatial sound pre-pass in the background.** (source: 2.0.4)
- **Spherical information of 360 export** — check in real players for MP4, MOV, MKV and WebM. (source: 1.3.0)
- **Video format presets and frame effects in 360 export** — the 360 export keeps the sphere's own size and ignores presets and Change aspect, Scale and Move; apply them or say so. (source: 1.3.0, 2.0.4)
- **Mixed 360 and flat clips** — exported as the flat view only. (source: 1.3.0)
- **Movable order of sphere-fixed items** — let them move and the export follow. (source: 2.1.0)
- **Enlarge word and Typewriter on 360 clips** — drawn as plain text today; draw them on the sphere. (source: 2.1.0)
- **Stereo 3D, cube maps and 180° video** — scope decision, last in this band. (source: 1.2.6)
- **Timer on a 360 clip** — the timer effect is not specified for 360 clips; decide how it is drawn on the sphere. (source: 4.1.0, postponed from the 4.1.0 request)

## Priority 12 — Video player
Why: the player only watches video; none of these is needed for editing.
- **Picture subtitles on 360 clips.** (source: 2.0.4, REQ-253)
- **Picture subtitles at a start or a pause** — a picture subtitle already on screen appears at its next change. (source: 2.0.4, REQ-253)
- **Separate audio tracks in the player** — separate tracks add Audio menu entries in the player. (source: 3.3.0 architecture)
- **Playlist total shows dashes until every length is known** — the list total of the player's playlist is shown once all lengths are known; a partial total or an earlier total would help. (source: 3.2.0, known limitation)
- **Lighter ffmpeg build for the player** — measure the installers first. (source: 1.6.0)
- **Audio decode errors in the player** — an audio file that fails to decode stops silently; a message would tell the user why. (source: 4.1.0, known limitation)

## Priority 13 — Quality, documentation and tests
Why: keeps the code and tests healthy and replaces assumed numbers with measured ones; low urgency.
- **Measured quality goals** — detection time, regressions and speed are assumptions. (source: 0.3.0)
- **4K and 8K frame times** — preview and 360 view against REQ-104. (source: 1.3.0)
- **Headless frame-time baseline.** (source: 1.2.0)
- **Feature coverage script and one status format** — `scripts/feature-coverage.sh` ignores statuses written "(implemented; ...)", so 320 of the 338 implemented requirements were counted at 3.1.0; accept that form and settle one status format. (source: 3.1.0, feature coverage check)
- **Faster test suite and smaller 360 pictures in tests.** (source: 0.3.0, 1.6.3)
- **Tests wait for state, not for a returned frame** — the fake ffmpeg answers instantly, so a test that unwraps a frame returned by `poll_until` can see none; the preview tests that do this (`poll_until(...).unwrap()` in `src/preview.rs`) should wait for the state they check, such as the shown key. (source: 3.1.0)
- **Timing tests on a busy or loaded machine** — the LUT preparation test in `src/app` has a 200 ms limit and the bullet-time timing test is sensitive to a busy machine; measure them on a loaded machine and give limits that do not depend on the load, or run them alone. (source: 3.1.3, 3.3.0 quality)
- **CI time** — push check (QG-06), pinned ffmpeg download, installer job, cycle check. (source: 1.6.1, 2.0.1, 2.0.2)
- **Preview copies** — a lighter preset; copies for 720p sources under Automatic (none today). (source: 0.3.0, 0.2.0)
- **Preview cache cleanup on a worker** — the cleanup runs on the interface thread. (source: 2.0.4)
- **Large-file memory test.** (source: 0.4.2)
- **Stable computer identity on virtual machines.** (source: 0.3.0)
- **Interface tests with a harness** — `egui_kittest` if the helper grows. (source: 1.1.0)
- **Split the application module** — `src/app.rs` (1,962 lines at 3.1.0), `src/render.rs`, `src/ui/popups.rs` (881 lines) and `dispatch_inner`, when next changed. (source: 1.1.0, 1.6.3, 3.1.0 architecture)
- **One keyframe module for the 360 camera and the picture.** (source: 1.5.0)
- **Cycle check limits** — macro-generated cycles and `#[path]` files are not followed. (source: 2.0.1)
- **Shared core crate** — only if a fourth program is planned; the screen recorder is the third. (source: 1.6.0)
- **Quality gates QG-22 to QG-27** — confirm numbering. (source: 2.2.0)
- **Architecture docs in line with the build** — `docs/architecture-packaging.md`, the bullet-time speed formulas (ADR-286) and the mix order (ADR-293) follow the build. (source: 3.3.0 architecture)
- **Documentation check for community files** — `scripts/docs-check.sh` does not scan the community files in the root (`CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md`) and the `.github` templates for forbidden terms and broken links. (source: 3.1.3, known limitation of the check)
- **Stricter pull request template test** — `tests/community.rs` checks that the pull request checklist names the five local checks; it could compare the list with the commands in `CONTRIBUTING.md` and `.github/workflows/build.yml`. (source: 3.1.3, community tests)
- **Test memory cap (8 GB) as a written rule for the test runs.** (source: 1.6.2)
- **Checks not run locally for 4.0.1** — `cargo deny`, `scripts/notices.sh --check` and the clippy passes with `--no-default-features` and `--all-features` were not run on the development machine; run them in CI or by hand. (source: 4.0.1)
- **Histogram CPU cost** — the live audio histogram in the player may use noticeable processor time; a risk. (source: 4.1.0, R-41-1)
- **Large frame send** — sending a frame to the LUT generator copies a large picture; a risk. (source: 4.1.0, R-41-2)
- **Timer above 59 minutes** — the mm:ss format of the timer for minutes above 59 is a risk. (source: 4.1.0, R-41-3)
- **Library upgrade on other graphics** — the eframe/egui 0.38 upgrade may behave differently on other graphics hardware. (source: 4.1.0, R-41-4)
- **Move ureq to aws-lc-rs** — ureq uses rustls with ring; switch when CI can verify the aws-lc-rs build. (source: 4.1.0, library decision)

## Priority 14 — Splash, project page and packaging
Why: presentation items; they matter when the page or the start screen changes.
- **Animated splash picture** — decide the REQ-134 wording. (source: 1.6.0)
- **Splash summary from the changelog** — take the two summaries from the changelog. (source: 1.6.0)
- **Missing splash picture or summary** — build without the splash or not. (source: 1.6.0)
- **Splash picture size in the programs.** (source: 1.6.2)
- **Smaller project page images** — about 341 KB of GIFs. (source: 1.4.1)
- **Content-Security-Policy hashes on the project page.** (source: 2.0.4)
- **Package list for the player on crates.io** — only if published. (source: 1.6.2)
- **Retry for the packaging tools and sources** — `cargo install cargo-packager` and the `git clone` in `scripts/package.sh` have no retry, unlike the other downloads (retry on any error since 3.3.1). (source: 3.3.1, retry after HTTP 618 on the build server)
- **Newer tool releases not checked** — NSIS, appimagetool, the AppImage runtime and cargo-deny were not checked for newer releases in 4.1.0. (source: 4.1.0, library check)

## Accepted limits (explained, not planned)
- **Installers are not code-signed** — each system asks for a one-time confirmation; signing is not planned. (source: 2.0.2, decision)
- **Subtitles need AVX2, FMA and F16C on Windows and Linux** — older processors get a message; the check was tested with simulated processors only. (source: 0.3.0)
- **Text items use installed fonts** — a missing font falls back to the bundled font with a note. (source: 1.3.0)
- **Generator sample pictures** — the two supplied pictures have a checkerboard painted in and weigh 2 to 3 MB; kept as they are by Andrea's choice. (source: 4.0.1, decision)
- **Paraphrased subtitles** — matching works only as well as the text follows the speech; a message says so. (source: 1.2.0)
- **Moved subtitle lines shown together can overlap** — a warning only. (source: 2.0.3, D53)
- **Subtitle lines and text items keep their place in the frame** — they do not follow Scale or Move. (source: 1.4.0)
- **Texts saved before 2.0.3** open with Readability None and the measured size of their box; large multi-line texts may shrink; a one-time message says so. (source: 2.0.3)
- **Text size cap** — 10% of picture height unless a maximum is set (2% to 50%). (source: 2.0.3, 2.2.0)
- **Clips added after a whole-video effect** — they do not get it; a note appears. (source: 1.6.1, REQ-147)
- **A whole-video Scale or Move is a separate copy on each clip**, edited in its clip's popup. (source: 2.2.0, REQ-148)
- **Keyframes are straight unless eased.** (source: 1.5.0)
- **Frame effects re-encode even at defaults; speed clips do not merge with other speeds** — by design. (source: 1.5.0, 2.3.0)
- **Copy and Cut put the marker text on the clipboard.** (source: 2.0.4)
- **LUT preparation of a 256-point table takes about 12 s** — D63. (source: 2.2.0)
- **.3dl and .csp files up to 64 MiB; .cube up to 256 points and 512 MiB.** (source: 2.1.0)
- **A missing LUT file stops export until found, or export without the LUT.** (source: 1.6.0)
- **LUT below Change aspect does not grade the fill** — a user choice. (source: 2.2.0)
- **NVIDIA driver 610 or newer** — an older driver uses the normal method. (source: 0.4.x)
- **Preview of 1280 x 720 sources under Automatic gets no copy.** (source: 0.2.0)
- **No 360 switch; a video without spherical information is flat.** (source: 1.4.0)
- **Overlap MOV drawn opaque without alpha.** (source: 2.3.0)
- **A file not yet analysed shows its audio track as "Track 1".** (source: 3.1.0, accepted by Andrea)
- **The Subtitles effect's audio track choice is not kept in the project** — the popup asks again. (source: 3.1.0, accepted by Andrea)

## Not planned
- **Remembering export choices in the project or in Settings** — the dialog keeps them for the session. Decided 2026-11-17.
- **Rewriting H.264, AAC and other codecs in Rust** — ffmpeg's encoders are tuned with SIMD. Decided 2026-11-16.
- **Slower speech engine for old processors** — dropped 2026-11-14.
- **Keeping layout and recent projects in versions before 1.1.0** — accepted 2026-11-15.
- **Starting the executables job in parallel with the checks** — rejected 2026-11-19.
- **Code signing and notarisation** — installers stay unsigned. Decided 2026-11-20.
- **Custom resolutions, frame rates, bitrates and encoder options.** Decided 2026-11-20.
- **A separate vendor pipeline for hardware export.** Decided 2026-11-20.
- **Translated interface** — English only (REQ-245, D60).
- **Opening projects from newer versions in older versions** — refused by design.
- **Binary input for 256-point LUTs and a smaller preview table** — measured; the full `.cube` table stays (D63, REQ-312).
- **Manual crop of a clip** — removed in 2.3.0 (Andrea, 2026-11-22); Change aspect frames a clip.
- **Keeping the 360 switch of 1.3.0 projects** — dropped on opening.
- **Speech model for Enhance speech** — normalisation with no model file (D61, 2026-11-21).
- **Picture strips with effects** — strips show the clip without its effects; not planned unless asked. (source: 3.2.0)
- **Fixed-copy mode for project as media** — an imported project always follows its source; not planned unless asked. (source: 3.2.0)
