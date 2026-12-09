# Changelog

Changes since the last release, newest first. Each entry: version and date-time. On release the entries become `releases/<version> - <name>/RELEASE_NOTES.md` and this file is cleaned.

## 4.1.0 — 2026-12-08 23:13 +0000

### Added
- Round trip between the editor and the LUT generator: Apply LUT sends the frame at the playhead to the generator, and the generator sends its LUT back to the clip; a send works only when the other program is open or installed (REQ-403 to REQ-405, [LUT generator](business-lut-generator.md), [LUT](business-lut.md)).
- Timer effect: a picture item with a countdown or a growing time as mm:ss, with font, colour, size and an optional fade out at zero (REQ-406 to REQ-408, [Timer and vignette](business-timer-vignette.md)).
- Vignette effect: a clip effect that darkens the edges and brightens the centre, with a movable, resizable circle, Keep circle and softness (REQ-409 to REQ-411, [Timer and vignette](business-timer-vignette.md)).
- Audio files in the player, with a live histogram of the sound in the picture area (REQ-412, REQ-413, [Video player](business-player.md)).
- Player: a Stop button for audio files.
- LUT generator: a size selector for the 3D LUT (17, 33 or 65 points per edge).

### Changed
- Every library with a newer released version is upgraded, with no visible change (REQ-414, [Platforms](business-platforms.md)): eframe and egui 0.37 to 0.38.0, harfrust 0.12 to 0.16.2, skrifa 0.44 to 0.50.0, serde 1.0.230, serde_json 1.0.157, ureq 3.6.0, jiff 1.1.0, syn 3.0.10 (tests only), and transitive crates (ahash, cc, http, getrandom, rustls, memchr, unicode-segmentation and others). Kept on purpose: winit 0.30 (0.31 is a pre-release), ffmpeg 9.1-7 (no newer month-end build yet), and ureq on rustls with ring.
- Received LUTs (from the LUT generator) are kept in the per-user data folder.
- Project format 18.
- Effects list: Vignette after Apply LUT and Add Timer after Add Text (amends REQ-075, [Effects](business-effects.md)).
- Architecture: the timer, vignette and round trip designs ([Timer and vignette](architecture-timer-vignette.md), [Round trip](architecture-round-trip.md), ADR-311 to ADR-320); project format 18.

## 4.0.1 — 2026-12-02 22:42 +0000

### Added
- The LUT generator, a fourth program `videolore-lut-generator` in the same installer, for tuning a picture (Brightness, Contrast, Saturation, Ambience, Highlights, Shadows, nine colour sliders, undo, 16-bit precision) and for making a 3D LUT from an original and a modified picture, as `.cube`, `.3dl` or `.csp` (REQ-393 to REQ-401, [LUT generator](business-lut-generator.md)).
- Project page: the screen recorder picture sits on the left beside its text, each "More in this release" item opens a short description, and "Evolution of this project" opens at the latest release (REQ-390 to REQ-392, [Continuous quality and cache](business-quality.md)).

### Changed
- The LUT generator is the new workspace member `videolore-lut-generator` in `lut-generator/` ([LUT generator architecture](architecture-lut-generator.md), ADR-299 to ADR-310).
- The bundled ffmpeg moves to the 2026-11-30 month-end build: FFmpeg 9.1 on Linux, Windows and macOS (was 9.0.2). Screen recording is adapted to FFmpeg 9.1.

### Fixed
- The bundled ffmpeg is a fixed, published release, not a daily build that may be removed (REQ-402, [Installation](business-install.md)).

### Workflow
- CI and the version and coverage scripts cover the LUT generator; the workflow clone templates were reviewed, with no content change.

## 4.0.0 — 2026-12-01 20:18 +0000
- Version 4.0.0 opened after release 3.3.1 "screen-spy + timeline and reverse bullet time". New README poem. Project page regenerated for release 3.3.1.
