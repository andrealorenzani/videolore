# Roadmap tasks

The [roadmap](roadmap.md) split into suggested versions and batches, in the order of implementation. This is a suggestion, not a commitment: Andrea chooses what is built and when.

## Version numbers
- Each development gets one new version: the last number goes up by one. After the release of 3.3.1 the next version is 4.0.0; the batches below are the developments 4.0.1 to 4.0.14 in that order (the same rule as after 2.3.0).
- A batch may need more than one development. Andrea can name a minor version (for example 4.1.0) for any batch.
- Format changes (project file) are grouped where possible, because each one makes older versions refuse the newer file: they go into 4.0.8 and 4.0.10 only, each with one fixture test.

## Summary

| Version | Batch | Goal |
|---|---|---|
| not a version | Release checks (Priority 1) | Manual checks 51 to 57 first, then the others; measurements, release notes and decisions Andrea must make |
| 4.0.1 | Pinned ffmpeg and native builds | Re-pin before mid December 2026; native Windows and macOS builds run; CI time |
| 4.0.2 | Installers and platforms | The one installer leaves no old installs behind; platform behaviour |
| 4.0.3 | Text on the picture | Texts stay useful when the picture or the video moves |
| 4.0.4 | Editing, timeline and imported projects | Safer editing; project as media is steadier |
| 4.0.5 | Subtitle accuracy and features | Reused subtitles reach the accuracy target, or the decision is recorded |
| 4.0.6 | Export speed | Faster is quicker on more computers; large frames and blurred fill measured |
| 4.0.7 | Hardware reach | Hardware export verified on more systems and cases |
| 4.0.8 | Overlap media and picture items | Overlap limits and large files settled; the overlay format change of the batch |
| 4.0.9 | Screen recorder | Real-system checks, measurements and the options left out of 3.1.2 |
| 4.0.10 | Audio tracks, music and transitions | Mixed tracks do not clip; absolute-time items settled; the subtitle track choice kept |
| 4.0.11 | Effects, frame and LUT | Clean audio default, effect order copies, LUT safety |
| 4.0.12 | 360 video and bullet time | Bullet-time export speed and the 360 details |
| 4.0.13 | Video player | Picture subtitles, separate tracks and a lighter player package |
| 4.0.14 | Quality, documentation and page | Code health, tests, documentation, splash and project page |
| continuous | Measurements | Done with the batch they measure |

## Not a version — Release checks (Priority 1)
- **Goal**: the checks that need real systems, hardware and ears, and the decisions the maintainer makes; the release notes that users must read.
- **Items**: manual checks 51 to 57 (3.3.0, high priority), 42 to 50 (3.2.0), 36 and 37 (3.1.0), of 2.0.4; measurements of 2.0.3, 3.1.0 and 3.2.0; the REQ-177 decision and the second speech clip; the REQ-315 decision on integrated graphics; player builds on real systems; the 1.5.x format 8 check; Clean audio and MP3 by ear; Windows and macOS test runs; the moving-camera measurement on 9.0.2; release notes of 2.2.0, 2.3.0, 3.1.0, 3.2.0 and 3.3.0; one release run to review the process.
- **Depends on**: Andrea. The results go to [release verification](business-verification.md). The native builds of 3.3.x and the pin are in 4.0.1, which comes first.

## 4.0.1 — Pinned ffmpeg and native builds
- **Goal**: the pinned ffmpeg stays downloadable and the programs are built natively on each system before the next release.
- **Items**: URGENT re-pin of the ffmpeg daily build (or a project-held copy); native Windows and macOS builds and installers of 3.3.x run from the Build job on GitHub; Windows and macOS test runs with the pinned ffmpeg; glibc limit check for the Linux setup executable; broken pipe in the ffmpeg version check; CI time (push check, pinned download, installer job, cycle check).
- **Why together**: all touch the pin, the packaging script and the CI jobs.
- **Order inside**: the re-pin first (the pin is removed in mid December 2026); then the native builds; then the CI time.
- **Depends on**: nothing open; the alternatives of the URGENT item are the month-end 2026-10-31 build or 9.1 (decision in the item).

## 4.0.2 — Installers and platforms
- **Goal**: the one installer of 3.3.0 leaves nothing behind, and the programs behave like normal windows on each system.
- **Items**: old per-program installs not removed; macOS shared ffmpeg after the Trash; Linux installer ignores XDG_DATA_HOME; shared ffmpeg lookup order on each platform; Quit item in the macOS menu; Wayland drag and drop (when the library supports it); idle heartbeat for the one-window lock; detection during installation (decision); builds of 1.2.0 on real systems; other systems (Intel Macs, ARM Windows, Linux; decision); notices after each version bump; player notice file version line (decision); legal review of source offers (Andrea).
- **Why together**: installer and window behaviour of the three programs.
- **Order inside**: the installer items first (most users meet them); then the window and lock items.
- **Depends on**: 4.0.1 (the installers are built with the pinned ffmpeg); the Wayland item on the windowing library's support for drops.

## 4.0.3 — Text on the picture
- **Goal**: texts stay useful when the picture or the video moves.
- **Items**: migrated text sizes (offer the old size only if asked); text and picture moves (follow the picture or warn; the edge cut today); text that follows video edits (decision: still true at 3.3.1); text in the .srt file (decision); longer text times (raise the 24-hour limit if needed); font scan repaint; CJK measuring font; subtitle font copy and padding on macOS and Windows.
- **Why together**: all change text placement and text data on the same screens.
- **Order inside**: the decisions first (text follows the video edits; text in .srt); then the fixes.
- **Depends on**: Andrea's decision on text and video edits (also in the decisions list).

## 4.0.4 — Editing, timeline and imported projects
- **Goal**: editing protects the user, and an imported project stays reliable.
- **Items**: keyframe popup usability; undo steps lost when a media file is removed; multi-selection lost (report needed); sub-second ruler labels; project as media follows its source on reopen (decision); cleanup and retry of project as media; limits and cost of project as media (decide on real projects).
- **Why together**: timeline and editing screens and the project-as-media code.
- **Order inside**: the undo and selection fixes first; then project as media.
- **Depends on**: real projects for the limits and the cost.

## 4.0.5 — Subtitle accuracy and subtitle features
- **Goal**: reused and generated subtitles reach the 90% and 0.3 s target, or the decision is recorded and the strict test is set.
- **Items**: meet the accuracy target (REQ-177); pace-aware method judged on the second clip; five-minute real-speech test (REQ-178); gated alignment test on CI's versions; larger speech levels measured; replaced files re-checked; subtitle fonts for other scripts (licence check of each font); editor preview and style-preserving track of "As subtitle track"; Enlarge word and Typewriter in subtitle files (decision); text from picture-based tracks (OCR, later); style per line, custom style editor, translation, other speech models (last); Typewriter caret and typing sound; preview cache key for Typewriter.
- **Why together**: all change the alignment and subtitle export code.
- **Order inside**: the decision and the second clip first; then the measurements; then the features.
- **Depends on**: Andrea's decision on the target and the second clip `tests/fixtures/align/second-clip-30s.wav`. Without them the batch is only the measurements and the font licence checks.

## 4.0.6 — Export speed
- **Goal**: Faster is quicker than Best quality on common computers, and export of large material is measured and faster.
- **Items**: make Faster really faster on integrated graphics (cheaper check, or a target per kind of graphics); decode and upload speed; busy-or-hanging test and skip rule; 4K and HEVC preset speed; large-frame export (warn or limit; the 4096 px cap stays); blurred fill export time; playback of the blurred fill and Scale in the preview; Clean audio cost in the preview; cost of non-default orders.
- **Why together**: all change the export and preview pipelines and their timing.
- **Order inside**: measure first (integrated graphics, 4K, large frames, blurred fill); then the check; then the preview.
- **Depends on**: Andrea's decision on REQ-315 and a QG-05 baseline on an Intel laptop.

## 4.0.7 — Hardware reach
- **Goal**: hardware export works on more systems and cases, and each system is verified.
- **Items**: verify on Windows (NVIDIA, Intel, AMD), Linux (NVIDIA, AMD) and macOS (Apple); Ubuntu 24.04 with the included ffmpeg (decision: ffmpeg build or libva); Fedora note; Intel HEVC with newer drivers; choice of the graphics card; hardware check of 360 export with texts and of frame effects; alpha decoding on real graphics.
- **Why together**: all need the same QG-05 checklist and test hardware.
- **Depends on**: 4.0.6 (the check is the base); real hardware of Andrea or testers.

## 4.0.8 — Overlap media and picture items
- **Goal**: overlaps are easy to use, and the limits and the large-file cost are settled.
- **Items**: memory and time of large overlay files; full-size preview of large overlays (after measuring); drawn handles on the overlap box; lane zoom; re-probe MOV at use; sound of MOV overlaps (decision); number of overlaps per clip (decision); split keeps overlaps per half (check); default place of new picture rows (check); picture item limits (decision); overlap in 360 export (decision); format changes: overlay keyframes and rotation (only if asked) and removal of old picture items (only when no project needs them).
- **Why together**: all are overlap and picture-item behaviour; the format changes go into one development with one fixture test.
- **Order inside**: measurements and decisions first; then handles and lane; the format changes last, with the project format test.
- **Depends on**: the 16 MP limit and the overlay format of 2.3.0; a 2.3.0 project fixture for the format test.

## 4.0.9 — Screen recorder
- **Goal**: the options left out of the 3.1.2 recorder are designed and measured, and its checks on real systems are done.
- **Items**: real-system checks (manual checks 38 to 41 of 3.1.2); measurements on Windows and macOS; native Wayland recording; region and window capture; pause and resume; hotkeys; choice of sound source or separate tracks; level control; hardware encoders; wait for the macOS system-audio permission; faster Start; Linux default-source check; crash keeps all but about one second; automated capture test for Windows and macOS; echo cancellation; manual Linux microphone check of the noise reduction; last 25 ms of sound.
- **Why together**: all are the one program; the sound items share the mixing code.
- **Order inside**: the real-system checks and the measurements first; the sound items next; the new capture options last, each with its own requirement.
- **Depends on**: real Windows and macOS systems and a real Linux microphone; a capture route for native Wayland.

## 4.0.10 — Audio tracks, music and transitions
- **Goal**: mixed tracks do not clip, the absolute-time items are settled, and the chosen track of the Subtitles effect is kept.
- **Items**: limiter for mixed tracks; items placed by absolute time (decision: music and texts that move with a cross dissolve); several audio tracks mixed into one export output; lossless export of a non-first track (stream copy); remember the Subtitles popup audio track per clip (format change); WebM with two audio streams check; assumptions to confirm (A-3.3-2, A-3.3-3, A-3.3-5, A-3.3-6).
- **Why together**: all change the audio mix and the export of tracks.
- **Order inside**: the limiter and the decision first; then the export of tracks; the format change last, with one fixture test.
- **Depends on**: Andrea's decision on the absolute-time items; the real-player check of WebM.

## 4.0.11 — Effects, frame and LUT
- **Goal**: new effect choices are safe for existing projects; LUT work keeps the colours the user expects.
- **Items**: Clean audio default on quiet speech (decision); keyframes for the text shadow; remove several whole-video copies at once; per-line order in the Applied effects widget; copy the order between clips; audio fades after the sound group (check); double-click on a clip that already has the LUT (keep or ask); time-based LUT progress; LUT colour management (decision); LUT loading cancelled on close; LUT file found in the background; Apply LUT cost with 33- and 65-point LUTs; exact conversion of combined Scale and Move (only if a user reports a change); effects section scroll at 800 px; more effect types (each with its own requirements first).
- **Why together**: all change the effect model, the order of effects or the LUT code.
- **Order inside**: requirements first for any new effect; the small fixes (cancel on close, background read) first.
- **Depends on**: requirements in the business documents before any new effect.

## 4.0.12 — 360 video and reverse bullet time
- **Goal**: bullet time exports faster and the 360 export is clear about what it keeps.
- **Items**: bullet-time export speed; fast bullet-time turn; bullet-time measurements (pitch over the top, turn cost, 24 degrees per frame at 0.5 s); faster 360 and moving-camera export; GPU or SIMD path for reprojection (if the 8K target is missed); instant look-around; roll in the spatial sound; four-channel sound order check; spatial sound pre-pass in the background; spherical information check in real players; video format presets and frame effects in 360 export (decision); mixed 360 and flat clips; movable order of sphere-fixed items; Enlarge word and Typewriter on 360 clips; stereo 3D, cube maps and 180° (scope decision, last).
- **Why together**: all are 360 behaviour and its camera.
- **Order inside**: bullet-time speed first (it is new and slow); then export details; then the camera.
- **Depends on**: 4.0.14 (the shared keyframe module) before the camera items.

## 4.0.13 — Video player
- **Goal**: the player shows every subtitle, plays every audio track, and is smaller.
- **Items**: picture subtitles on 360 clips; picture subtitles at a start or a pause; separate audio tracks in the Audio menu; playlist total shown partly or earlier; lighter ffmpeg build for the player (measure first).
- **Why together**: the player's subtitle and audio menus and its package.
- **Depends on**: 4.0.12 if the 360 subtitles share its code; 4.0.10 (the separate tracks of the export) for the Audio menu.

## 4.0.14 — Quality, documentation and page
- **Goal**: the code stays healthy, the largest modules are split, and the tests, the documents and the project page are right.
- **Items**: one keyframe module for the 360 camera and the picture; split the application module and the graph module, with `dispatch_inner` split by area; smaller 360 pictures in tests; faster test suite; tests wait for state (the preview tests); timing tests on a busy machine; interface tests with a harness (only if the helper grows); measured quality goals and frame times (4K and 8K); headless frame-time baseline; feature coverage script and one status format; cycle check cost and limits; QG-22 to QG-27 numbering; preview copies with a lighter preset and copies for 720p sources; cache cleanup on a worker; large-file memory test; stable computer identity; test memory cap (8 GB) as a written rule; documentation check and pull request test for the community files; architecture docs in line with the build; splash items (animated picture decision, summary from the changelog, missing-file behaviour, picture size); project page images and Content-Security-Policy hashes; package list for the player (only if published); shared core crate (only if a fourth program is planned).
- **Why together**: all are code health, tests and the release presentation; they go alongside the batches that touch the same code.
- **Order inside**: the keyframe module before 4.0.12's camera items; the splits when the code they touch changes.

## Dependencies between batches (short)
- Release checks (decisions and manual checks) run beside 4.0.1; the decisions before 4.0.3, 4.0.5 and 4.0.6.
- 4.0.1 (pin and native builds) before 4.0.2: the installers are built with the pinned ffmpeg.
- 4.0.6 before 4.0.7: the hardware reach uses the check.
- 4.0.8 and 4.0.10 are the only format changes of this series; each one makes older versions refuse the newer file.
- 4.0.14 (keyframe module) before 4.0.12 camera items.
- 4.0.13's picture subtitles on 360 clips follow 4.0.12 when both change the same 360 subtitle code.

## Decisions Andrea needs to make
- REQ-177: a larger speech model, or keep the target with its known limitation (4.0.5).
- REQ-315: accept the 9% on integrated graphics, or keep the 20% target open (4.0.6).
- Ubuntu 24.04 hardware export: an ffmpeg build or a shipped libva (4.0.7).
- Text follows the video edits, and text in the .srt file (4.0.3).
- Sound of MOV overlaps, and the overlap limits (4.0.8).
- Items placed by absolute time when a cross dissolve moves clips (4.0.10).
- Clean audio default on quiet speech (4.0.11).
- LUT colour management (4.0.11).
- Scope of 360 export presets and frame effects (4.0.12).
- The URGENT pin: the Linux and Windows build to use (4.0.1).
