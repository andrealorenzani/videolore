# Changelog

Changes since the last release, newest first. Each entry: version and date-time. On release the entries become `releases/<version> - <name>/RELEASE_NOTES.md` and this file is cleaned.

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
