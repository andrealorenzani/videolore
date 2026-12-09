# Business

## Purpose
videolore is a simple, offline desktop video editor for people who make short clips for social media. It focuses on fast cutting and joining of clips, fades, background music, automatic subtitles, effects and quick export. It installs with one double-click on Windows, macOS and Linux, with everything it needs (including ffmpeg), and sets itself up for the computer at first start.

All edits are non-destructive: source files are never modified. The separate **videolore player** (since 1.6.0) only watches videos; it never edits.

## Users
- **Social content creators** who are not editing experts and want a publishable clip quickly, often with captions and music.
- **Hobbyists** editing personal videos.
- **People who record their screen** for demos and tutorials, who want a quick recording without an editor (3.1.2, [screen recorder](business-screen-spy.md)).
- **People who want their own colour look** without colour training, who make a LUT file from a picture with sliders, or from an original and a modified picture (4.0.1, [LUT generator](business-lut-generator.md)).

Not the target: professional editors who need multitrack video, colour grading beyond LUTs or advanced effects.

## Constraints
- **ffmpeg is bundled** in every installer; a user-chosen ffmpeg can be configured instead.
- **Works fully offline.** The only network access is the one-time, user-approved download of the speech model of the chosen subtitle quality level, from fixed secure addresses (or the user provides the file).
- **Settings belong to the program, never to a project**; the main part of Settings uses plain words, technical details stay in "Advanced".
- **Installers are not code-signed** (decided by Andrea in 2.0.2; signing and notarisation are not planned). The README explains the first-launch steps.
- **Every choice of Andrea** is listed in [Choices made by Andrea](andrea-choices.md).

## Key decisions
- Export has a dialog (file, mode, video and audio format, 360 choice); the output format is automatic ("Same as source") by default. Presets stay fixed.
- Stream copy only when the result is guaranteed frame-accurate; correctness before speed.
- Fades: 0.1 s up to half the shorter clip (REQ-274). The layout is resizable, hideable and dockable; every command is in the menus.
- Each effect applies to one clip (drag or right-click) or to the whole video (double-click). A whole-video effect is a copy on each clip (REQ-147, REQ-148). Whole-video Fade IN/OUT keeps first start and last end (REQ-083).
- Hardware export always goes through ffmpeg (bundled, or the one the user chose); no vendor pipeline. Best quality stays the default; every hardware result is checked and redone with the normal method on any problem.
- The 360 export prioritises speed (fastest preset within 1.5 times the Best quality size).
- Subtitles: when a video has its own subtitles, the user chooses between their text (matched to the speech) and recognition; the video's text is never replaced.
- Text items are objects on the picture with their own lane, not video tracks; the text size follows its box, capped at 10% of the picture height, with an optional per-text maximum (D64).
- Change aspect applies to the whole video, or to a clip with Fit and empty space (REQ-326). Scale, Move and Volume are keyframed; the change between keyframes is straight unless eased.
- A 360 clip is recognised only from its file's information; a 360 video is shown through a camera the user turns; texts and subtitles on a 360 clip are anchored to the sphere.
- Effects in the Applied effects column are reorderable inside their group (picture or sound); Change speed stays fixed and first.
- An overlap (Overlap media) is bound to one video clip; its GIF or MOV plays once and is transparent after the animation (REQ-328 to REQ-330).
- Crop is removed (REQ-283); Speed is the Change speed effect, not keyframed (REQ-281); Volume is its own keyframable effect (REQ-280).
- Project files are versioned; a project saved by a newer format is refused by an older program with a message and left untouched.
- Older processors get a clear message for subtitles instead of a fallback speech engine.
- The screen recorder (3.1.2) is a third separate program, like the player, so that a simple recording tool stays simple; it has no editing (see [Screen recorder](business-screen-spy.md)).
- Projects can be imported as media (3.2.0): the imported item follows its source project file and the user is warned that it may look different after a reload (REQ-371, REQ-372).
- The public repository follows GitHub's community standards (3.1.3); conduct reports go to community@andrealorenzani.name, security reports through GitHub's private reporting (see [GitHub community standards](business-community.md)).
- (4.0.1, Andrea 2026-12-02) The LUT generator is a separate program of this repository, in the same installer and release as the other programs, not part of the editor's effects; the project page gets a left-aligned screen recorder picture, a popup per "More in this release" item, and a timeline that opens at its latest release; the bundled ffmpeg moves to a published fixed build (REQ-390 to REQ-402).
- (4.1.0, Andrea) The editor and the LUT generator exchange the frame and the LUT, each when the other is open or installed (REQ-403 to REQ-405); timer and vignette are new effects (REQ-406 to REQ-411); the player plays audio files with a live histogram (REQ-412, REQ-413); every library with a newer release is upgraded (REQ-414).
- (3.3.0, Andrea 2026-11-28) Reverse bullet time is a 360-only effect (REQ-378 to REQ-382). Cross dissolve and fade colour extend the fades (REQ-383 to REQ-385). Volume and track can add tracks, mixed or as separate tracks (REQ-386, REQ-387). One installer holds the editor, the player and the screen recorder, with a choice (REQ-388, REQ-389).

## Documents
Each document is a short business description with its requirements (REQ-NNN) and acceptance criteria. Status of each requirement: `scripts/reqs-status.sh`; text: `scripts/req.sh REQ-NNN`.

### Editing and projects
- [Editing](business-editing.md) — media list, timeline editing, fades, Add media button, preview, projects, projects as media (3.2.0), memory use.
- [Timeline precision](business-timeline.md) — ruler marks that follow the zoom, a pointer line, picture strips in the clips with a setting (3.2.0).
- [Editing gestures, autosave and safety](business-editing-gestures.md) — autosave and crash recovery, timeline gestures, undo on file removal, guides and safe areas.
- [Window, menus and effects](business-ui.md) — window layout, menus, toolbar, shortcuts, status bar, clip details, right-click menus, recent projects, drag and drop.
- [Interface](business-interface.md) — remembered window and popups, hidden or docked sections, workspaces, toolbar, shortcuts, themes, text size, accessibility, English only.
- [Platforms and installers](business-platforms.md) — CI checks, installer and toolchain pins, double-clicked projects, the macOS menu bar, Linux archive launcher; (4.1.0) library upgrades.

### Effects and frame
- [Effects](business-effects.md) — the Effects list and popups, applying to a clip or the whole video, markers on the timeline.
- [Effects and frame options](business-effects-frame.md) — fades, music effects, Clean audio, Enhance speech, easing, Volume and track (3.3.0: added tracks, mixed or separate), blur strength, LUT strength, Change speed, Fit and empty space, PNG picture items.
- [Cross dissolve and fade colour](business-transitions.md) — (3.3.0) a boundary as fade through colour or cross dissolve; Fade IN/OUT from or into a chosen colour.
- [Frame](business-frame.md) — Change aspect (4:3, 16:9, 9:16; Fit on width or height; empty space as colour or blurred video; blurred fill fixed in 3.1.0), Scale and Move with keyframes.
- [Whole-video and keyframe clarity](business-keyframes.md) — whole-video keyframe copies shown apart, notice for clips added later, copying keyframes between clips.
- [Applied effects](business-applied-effects.md) — the column on the right of the preview: order of the effects of the selected clip, reorder inside each group, Change speed fixed.
- [Overlap media](business-overlap.md) — PNG, GIF and MOV with transparency over one video clip, with its own start, end and box; one shared lane on the timeline.
- [Timer and vignette](business-timer-vignette.md) — (4.1.0) a countdown or growing timer box on the picture with its font and fade out at zero; a vignette with a movable, resizable circle, dark edge, bright centre and softness.
- [Icons](business-icons.md) — icons from a free, GPL-compatible set across the editor and the player.

### Text and subtitles
- [Text](business-text.md) — multiline texts with Fade IN, Fade OUT, Blink and Slide in, time to live, colour, installed fonts, readability, size fitted to the box, Align and Reset.
- [Subtitles](business-subtitles.md) — automatic offline subtitles, speech model download, editing, reuse of a video's own subtitles, moving lines on screen, multi-selection; the Subtitles effect takes its audio track and subtitle track from the clip.
- [Subtitle accuracy](business-subtitle-accuracy.md) — long recognition has no lost words; the accuracy target of reused subtitles (REQ-177) is not met (see the [roadmap](roadmap.md)).
- [Subtitle styles](business-subtitle-styles.md) — Classic, Box, Word highlight (two colours), Enlarge word, Typewriter; shadows for texts and subtitles; As subtitle track; Enlarge word keeps its base.
- [Subtitle files and fonts](business-subtitle-files.md) — `.srt`, `.vtt` and ASS export, a switchable subtitle track, importing `.srt` and `.vtt`, fonts for Arabic and Devanagari.

### Picture, 360 and LUT
- [Boxes on the picture and 360 video](business-picture.md) — visible boxes to move and resize what sits on the picture, Context Menu commands, 360 looking and camera points of view.
- [360 video](business-360-video.md) — 360 marker in MKV and WebM, camera roll, keyboard control, speed-first 360 export, texts and subtitles anchored to the sphere, camera paths, spatial sound.
- [Reverse bullet time](business-bullet-time.md) — (3.3.0) a 360-only effect: the picture stops on a frame, the camera turns 360 degrees, the time restarts.
- [Apply LUT](business-lut.md) — `.cube`, `.3dl` and `.csp` LUTs on a clip or the whole video; favourites; background preparation with progress.
- [LUT generator](business-lut-generator.md) — (4.0.1) the separate program videolore-lut-generator: tune image and colour tools with a live picture, or a LUT from an original and a modified picture; export as `.cube`, `.3dl` or `.csp`; (4.1.0) send the frame from the editor and the LUT back to it.
- [Speed](business-speed.md) — preview of a 256-point LUT with progress, responsive interface, Faster export quicker on integrated graphics, 16 megapixel picture limit.

### Export, audio and performance
- [Export](business-export.md) — the Export dialog, stream copy or re-encode, progress and cancel, Apple-compatible HEVC, outputs.
- [Faster export](business-hardware-export.md) — hardware export (NVIDIA, Intel, AMD, Apple) with a check and automatic fallback, AV1 and VP9 presets, hardware decoding for the preview.
- [Music and volume](business-music.md) — the music track, volumes, Clean audio, music behaviour when the video is edited.
- [Settings, performance and safety](business-performance.md) — automatic setup at first start, Settings, older processors, responsiveness, safe handling of files and downloads.
- [Continuous quality and cache](business-quality.md) — preview cache limit, project page, engineering quality goals.

### Player and installation
- [Video player](business-player.md) — the separate player: one video, 360 view, subtitles, audio track menu, full screen, start screen, playlist (3.1.2: several videos from Open…, add at any time; 3.2.0: Playlist menu to move and remove, list total length, Take screenshot), "Open with" entries; (4.1.0) audio files with a live histogram.
- [Screen recorder](business-screen-spy.md) — the separate videolore-screen-spy program (3.1.2): preview, screen choice, output file, video and audio formats, start and stop recording; computer sound and the microphone mixed into one track (REQ-357); 3.2.0: noise reduction of the sound (REQ-377).
- [Splash screen](business-splash.md) — the start screen of the editor and the player: fixed pictures, summary of the version, "Show the start screen".
- [Installation](business-install.md) — one installer per operating system with a choice of the editor, player and screen recorder (3.3.0; 4.0.1: and the LUT generator), bundled ffmpeg, file association and icon, notices, first-launch steps.
- [Release verification](business-verification.md) — checks of a release on real systems; a manual checklist, not a blocker.

### Community
- [GitHub community standards](business-community.md) — code of conduct, contributing guide, security policy, support, issue forms, pull request template, repository settings (3.1.3).

## Versions 3.1.0 to 3.3.0 (delivered; deviations accepted by Andrea)
- **3.1.0** (REQ-334 to REQ-340): Enlarge word keeps its base (REQ-334 replaces REQ-333); "As subtitle track" style (REQ-337); blurred fill fix (REQ-335); Overlap media as its own Effects list row (REQ-336); player audio track menu (REQ-338); Subtitles effect with the clip's audio and subtitle tracks (REQ-339); Volume and track (REQ-340). Accepted: the Subtitles effect's audio track choice is popup state, not stored in the project; the blurred fill defect was in the preview, not the export; the "As subtitle track" preview uses the Classic look; a file not yet analysed shows "Track 1".
- **3.1.2** (REQ-341 to REQ-352, REQ-357, REQ-358; player REQ-355, REQ-356): the program videolore-screen-spy ([Screen recorder](business-screen-spy.md)): computer sound and microphone mixed into one track; WAV saved as MKV; Linux X11 and XWayland only; computer sound on macOS needs 14.6 or later. Player: Open… several videos (replaces the list, amends REQ-254), add at any time; REQ-138 follows REQ-355. Sound checks: Cancel start while the checks run; on Linux a monitor as default input refuses Start; on macOS the microphone question is answered before recording. Windows and macOS not verified on hardware: manual checks 38 to 41 pending.
- **3.1.3** (REQ-359 to REQ-366): GitHub community files, README Community section, and no internal workflow terms in the public files ([GitHub community standards](business-community.md)). By hand on github.com (Andrea): repository settings and the community profile check (REQ-365 is tested on the files and README links only).
- **3.2.0** (REQ-367 to REQ-377): timeline ruler marks, pointer line and picture strips ([Timeline precision](business-timeline.md)); projects imported as media with a reload warning ([Editing](business-editing.md)); player Playlist menu, list total and Take screenshot ([Video player](business-player.md)); noise reduction of the recorder's sound ([Screen recorder](business-screen-spy.md)). Accepted limits: a project file over 96 MiB is refused; one import takes at most 64 projects; the list total shows dashes until every length is known. Manual checks 42 to 50 pending.
- **3.3.0** (REQ-378 to REQ-389): reverse bullet time for 360 video ([Reverse bullet time](business-bullet-time.md)); cross dissolve and fade colour ([Cross dissolve and fade colour](business-transitions.md)); added audio tracks, mixed or separate ([Effects and frame options](business-effects-frame.md)); one installer with a choice of programs ([Installation](business-install.md)). Decided by Andrea: the camera turn is written into the 360 export (Q-BT1); the installer is a `.pkg` on macOS and a graphical installer with a choice page on Linux (Q-IN1); the two clips of a cross dissolve overlap by its length, so the timeline gets shorter (Q-XD1). Accepted 2026-11-30: no cross dissolve across a gap (the video has no gaps); added tracks are mixed after the main track's volume, mute, Clean audio and Normalise speech; when a file stops being 360, bullet time is switched off with a message; Reverse bullet time from the Effects list applies to the selected or playhead clip (no whole-video form). Installer names: `videolore-setup-<version>-windows-x86_64.exe`, `-macos-aarch64.pkg`, `-linux-x86_64.AppImage`.
- **Known limits of 3.3.0**: the installers are not verified on Windows, macOS or a real desktop; an old per-program install is not removed by the new installer. Manual checks 51 to 57 are open with high priority (released without them on 2026-11-30; see [Release verification](business-verification.md)).

## 4.1.0 (built)
- **Round trip with the LUT generator** (REQ-403 to REQ-405): the editor's Apply LUT sends the frame at the playhead to the [LUT generator](business-lut-generator.md); the generator sends its LUT back to the clip. Each program needs the other installed or open; a send from the generator to an installed but closed editor opens the editor with a new unsaved project whose Apply LUT favourites hold the LUT (Andrea, 4.1.0); a LUT with no clip context (the picture was imported from a file) goes to the Apply LUT favourites with a status line (Andrea, 2026-12-08).
- **Timer** (REQ-406 to REQ-408): a picture item with a countdown (mm:ss) or a growing time, centred when added, movable and resizable, with a font and an optional fade out at zero ([Timer and vignette](business-timer-vignette.md)).
- **Vignette** (REQ-409 to REQ-411): a clip effect that darkens the border and brightens the centre, with a movable, resizable circle, a Keep circle switch, and softness ([Timer and vignette](business-timer-vignette.md)).
- **Audio files in the player** (REQ-412, REQ-413): play with the videos, the picture area shows a live histogram ([Video player](business-player.md)).
- **Library upgrades** (REQ-414): every library with a newer release, with no visible change ([Platforms](business-platforms.md)).

## Known limitations
The list for users is in the [README](../README.md#known-limitations). The open items are in the [roadmap](roadmap.md); the cleaned hand-off of each release is in the release notes of the [releases](../releases/) folder.

## Out of scope
- Effects in the timeline's picture strips (source frames only, REQ-369); a project imported as media is not frozen at the time of import (REQ-371).
- Multiple video tracks; picture-in-picture only as an overlap bound to one clip; a clip's main audio track is one (REQ-340); added tracks are only mixed or kept separate (REQ-386), with no other mixer controls.
- Colour grading in the editor other than applying a LUT file (colour tools and LUT creation are in the separate [LUT generator](business-lut-generator.md)); keyframe animation other than Scale, Move and Volume; transitions other than fades through black or colour and cross dissolve (REQ-383).
- Editing, saving or exporting in the video player; a waveform display of audio files in the player (4.1.0 shows a histogram only).
- Keyframes for the timer and the vignette; a timer that follows the clip's time or sound (4.1.0).
- Accounts, cloud storage, sync, collaboration, direct upload to social networks, mobile versions.
- Custom resolutions, frame rates, bitrates and encoder options; a separate vendor pipeline for hardware export; code signing (see [roadmap](roadmap.md#not-planned)).
