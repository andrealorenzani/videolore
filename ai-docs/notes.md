# ai-notes: documenter notes

Owner: documenter. Short notes for AI. The index is refreshed with `scripts/doc-index.sh <file>` after each change of a managed doc; read a paragraph with `scripts/doc-section.sh` or `sed -n 'A,Bp'`.

## Index of managed docs
Managed by the documenter: README.md, docs/roadmap.md, docs/changelog.md, docs/workflow.md, docs/scripts.md and docs/andrea-choices.md (documented here, Andrea's choices list). Other docs/*.md belong to their owners, who compact them.

- README.md § videolore — L1-27 (27 lines)
- README.md § What it is — L28-30 (3 lines)
- README.md § System requirements — L31-36 (6 lines)
- README.md § Installation — L37-44 (8 lines)
- README.md § Windows (x86_64) — L45-50 (6 lines)
- README.md § macOS (Apple Silicon) — L51-56 (6 lines)
- README.md § Linux (x86_64, Ubuntu LTS and Fedora) — L57-64 (8 lines)
- README.md § From source — L65-73 (9 lines)
- README.md § Usage — L74-117 (44 lines)
- README.md § Known limitations — L118-221 (104 lines)
- README.md § LUT generator — L222-224 (3 lines)
- README.md § Documentation — L225-229 (5 lines)
- README.md § Latest changes — L230-236 (7 lines)
- README.md § Community — L237-242 (6 lines)
- README.md § License — L243-248 (6 lines)
- README.md § Ode to the creator — L249-260 (12 lines)
- docs/roadmap.md § Roadmap — L1-4 (4 lines)
- docs/roadmap.md § Priority 1 — Release checks and release notes — L5-30 (26 lines)
- docs/roadmap.md § Priority 2 — Installation and platforms — L31-51 (21 lines)
- docs/roadmap.md § Priority 3 — Text on the picture — L52-62 (11 lines)
- docs/roadmap.md § Priority 4 — Subtitle accuracy and subtitle features — L63-79 (17 lines)
- docs/roadmap.md § Priority 5 — Editing, timeline and imported projects — L80-89 (10 lines)
- docs/roadmap.md § Priority 6 — Export speed and hardware — L90-107 (18 lines)
- docs/roadmap.md § Priority 7 — Overlap media and picture items — L108-123 (16 lines)
- docs/roadmap.md § Priority 8 — Screen recorder — L124-144 (21 lines)
- docs/roadmap.md § Priority 9 — Audio tracks, music and transitions — L145-154 (10 lines)
- docs/roadmap.md § Priority 10 — Effects, frame and LUT — L155-177 (23 lines)
- docs/roadmap.md § Priority 11 — 360 video and reverse bullet time — L178-195 (18 lines)
- docs/roadmap.md § Priority 12 — Video player — L196-203 (8 lines)
- docs/roadmap.md § Priority 13 — Quality, documentation and tests — L204-229 (26 lines)
- docs/roadmap.md § Priority 14 — Splash, project page and packaging — L230-240 (11 lines)
- docs/roadmap.md § Accepted limits (explained, not planned) — L241-266 (26 lines)
- docs/roadmap.md § Not planned — L267-283 (17 lines)
- docs/changelog.md § Changelog — L1-4 (4 lines)
- docs/changelog.md § 3.3.1 — 2026-11-30 00:38 +0000 — L5-5 (1 lines)
- docs/changelog.md § Fixed — L6-9 (4 lines)
- docs/changelog.md § Changed — L10-14 (5 lines)
- docs/changelog.md § Workflow — L15-18 (4 lines)
- docs/changelog.md § 3.3.0 — 2026-11-29 21:50 +0000 — L19-19 (1 lines)
- docs/changelog.md § Added — L20-29 (10 lines)
- docs/changelog.md § Changed — L30-40 (11 lines)
- docs/changelog.md § Workflow — L41-43 (3 lines)
- docs/changelog.md § 3.2.0 — 2026-11-28 15:22 +0000 — L44-44 (1 lines)
- docs/changelog.md § Added — L45-51 (7 lines)
- docs/changelog.md § Changed — L52-56 (5 lines)
- docs/changelog.md § 3.1.3 — 2026-11-26 21:01 +0000 — L57-57 (1 lines)
- docs/changelog.md § Added — L58-67 (10 lines)
- docs/changelog.md § Fixed — L68-71 (4 lines)
- docs/changelog.md § 3.1.2 — 2026-11-26 19:03 +0000 — L72-72 (1 lines)
- docs/changelog.md § Added — L73-77 (5 lines)
- docs/changelog.md § Changed — L78-79 (2 lines)
- docs/changelog.md § Fixed — L80-81 (2 lines)
- docs/changelog.md § Workflow — L82-84 (3 lines)
- docs/changelog.md § 3.1.1 — 2026-11-26 00:20 +0000 — L85-85 (1 lines)
- docs/changelog.md § Workflow — L86-89 (4 lines)
- docs/changelog.md § 3.1.0 — 2026-11-24 19:37 +0000 — L90-90 (1 lines)
- docs/changelog.md § Added — L91-95 (5 lines)
- docs/changelog.md § Changed — L96-99 (4 lines)
- docs/changelog.md § Fixed — L100-101 (2 lines)
- docs/changelog.md § Workflow — L102-103 (2 lines)
- docs/changelog.md § Tests — L104-106 (3 lines)
- docs/changelog.md § 3.0.0 — 2026-11-22 17:22 +0000 — L107-108 (2 lines)
- docs/workflow.md § Agentic workflow — L1-4 (4 lines)
- docs/workflow.md § Agents — L5-21 (17 lines)
- docs/workflow.md § Commands — L22-31 (10 lines)
- docs/workflow.md § `/add-feature` pipeline — L32-50 (19 lines)
- docs/workflow.md § `/release` pipeline — L51-69 (19 lines)
- docs/workflow.md § Rules (full text in `AGENTS.md`) — L70-85 (16 lines)
- docs/workflow.md § Token economy — L86-96 (11 lines)
- docs/workflow.md § Skills — L97-103 (7 lines)
- docs/workflow.md § CI — L104-106 (3 lines)
- docs/workflow.md § Scripts — L107-121 (15 lines)
- docs/workflow.md § Hooks and settings — L122-124 (3 lines)
- docs/workflow.md § Repository — L125-127 (3 lines)
- docs/workflow.md § Where things live — L128-143 (16 lines)
- docs/workflow.md § Cloning the workflow — L144-157 (14 lines)
- docs/workflow.md § Workflow history — L158-179 (22 lines)
- docs/scripts.md § Scripts that read the documents — L1-17 (17 lines)
- docs/scripts.md § Requirements — L18-20 (3 lines)
- docs/scripts.md § Reading a long document — L21-23 (3 lines)
- docs/andrea-choices.md § Choices made by Andrea — L1-4 (4 lines)
- docs/andrea-choices.md § Process — L5-27 (23 lines)
- docs/andrea-choices.md § Text, subtitles and LUT — L28-35 (8 lines)
- docs/andrea-choices.md § Speed, overlap and effects (2.3.0) — L36-43 (8 lines)
- docs/andrea-choices.md § Open items — L44-45 (2 lines)

## Release hand-off: known limitations
RELEASE-CLEAN 3.3.1 (2026-11-30). The complete cleaned list of the README "Known limitations" (same facts, shorter wording). Source in brackets: the version or REQ where the limit comes from; "README" = the README item names no version and its origin is not recorded. Read by the Product Manager.

Installation and system
- Installers are not code-signed; each system asks for a one-time confirmation. [2.0.2, decision: signing not planned]
- Subtitles on Windows and Linux need AVX2, FMA and F16C; an older processor gets a message; the check was tested with simulated processors only. [0.3.0]
- Drag and drop does not work in Linux Wayland sessions. [1.1.0]
- macOS menu bar has no Quit item; Cmd+Q still asks about unsaved changes. [README; REQ-232 menu bar not checked on a real Mac]
- Chinese, Japanese and Korean subtitles and texts use the installed fonts (may differ or show empty boxes); Arabic and Devanagari are bundled; a missing text font is replaced by the bundled subtitle font, with a note in the text popup. [2.0.4 REQ-187/188]
- Copy and Cut put a marker text on the system clipboard. [README]
- The installers have not been checked on Windows, macOS or a real desktop; manual checks 51 to 57 are pending. [3.3.0; owner decision 2026-11-30 to release without them]
- The one installer does not remove the per-program installs of earlier versions; on macOS the shared ffmpeg stays after the programs go to the Trash; the Linux installer ignores `XDG_DATA_HOME`. [3.3.0]

Faster export (hardware)
- Needs NVIDIA driver 610 or newer; with an older driver the normal method is used and Settings → Advanced says why. [README]
- On Linux (Intel and AMD) it needs libva and the graphics driver; with the bundled ffmpeg it needs libva 2.21 or newer (Ubuntu 24.04 has 2.20, so hardware is skipped); a system ffmpeg chosen in Advanced can still use it. [README]
- On Fedora it needs the RPM Fusion "freeworld" video drivers for AMD and Intel (for example `mesa-va-drivers-freeworld`). [README]
- Faster is not always quicker: on integrated Intel graphics 14% quicker to 41% slower than Best quality before 2.2.0; in 2.2.0 one measured Intel computer was about 9% quicker, against the 20% aimed at; files may be a little larger. [REQ-315, 2.2.0]
- On the Intel driver tested on Ubuntu 24.04 hardware HEVC export is not usable; the normal method makes those files. [README]
- Verified on real hardware only on Linux with Intel integrated graphics; other combinations rely on the automatic fallback. [README]
- On a very busy computer the video hardware can be missed; an inconclusive check is repeated once in the background. [README]
- With more than one graphics card, NVIDIA is always preferred and the card cannot be chosen. [README]

Subtitles
- Subtitles taken from a video keep their text and line times exactly, but the word highlight timing is approximate: the accuracy target is not met (Fast model: 82% of the words matched, average start error 0.48 s; the 2.2.0 speech-region timing reached 43% of the words within 0.3 s, target 90%, so the earlier timing is still used). [REQ-177, 2.2.0]
- Matching a video's subtitles to the speech works only as well as their text follows what is said; translated or paraphrased subtitles get evenly spread words, and a message says so. [README]
- Moved subtitle lines shown at the same time can overlap; a warning marks them, nothing moves them apart. [README]
- Subtitles in scripts other than Latin, Greek and Cyrillic are not fully supported. [README]
- The `.srt` file has no subtitle positions; text items are not written to it. [1.3.0, README]
- Enlarge word and Typewriter are video effects only: `.srt`, `.vtt` and `.ass` keep plain text and times; Typewriter has no caret and no typing sound. [README]
- Projects with Enlarge word saved before 3.1.0 look different when opened (the words move apart by the 3.1.0 placement rule). [3.1.0]
- The As subtitle track style writes plain text and times with no styling; the editor preview draws it in the Classic look, so the preview differs from the track. [README]
- The Subtitles effect's audio track choice is not kept in the project; the popup asks again. [README]
- The shadow has one fixed distance and colour per text or subtitle style; it cannot change over time. [README]

Texts and boxes
- A text is at most 10% of the picture height unless its Maximum size is set (2% to 50%); its size is measured with the picture's font. [README]
- Texts of projects saved before 2.0.3 open with Readability None and the measured size of their box, so large multi-line texts may shrink; a one-time message says so. [2.0.3]
- A text or subtitle line dragged past a picture edge is cut in the preview and the export; the status bar counts such items; Move inside the picture brings them back. [README]
- A project with a text whose time to live is above 24 hours or below 0.1 s is refused as damaged; while editing, the time to live is limited to the video's length. [README]
- Subtitle lines and text items keep their place in the frame and do not follow Scale or Move. [README]
- Overlap media and PNG picture items are not drawn in a 360 video export; picture items take no text effects. [2.3.0]
- Overlap media: a MOV file is measured when added (not at each preview or export); its sound is not played; an overlap has no keyframes and no rotation; HEVC with alpha, and codecs the bundled ffmpeg does not read with alpha, are drawn opaque. [2.3.0]
- A file above 1920 x 1080 is drawn at half size in the preview; a 4000 x 4000 PNG takes about 830 MB in the export, and a still is decoded again for every frame (a 4 s still takes about 5 s to export). [2.3.0]

Editing, effects and LUTs
- Removing a file from the media list also drops the undo steps that refer to it. [README]
- Change aspect, Scale and Move make the export a re-encode, even at default values; a clip with a speed is re-encoded and two clips with different speeds cannot be merged. [README]
- The longer side of a frame is capped at 4096 px; a Change aspect on a large source can give a smaller frame; large frames export more slowly (time not measured). [README]
- Keyframes are straight lines unless a segment is eased; they show in the popup and on the clip's marker, not as timeline markers. [README]
- Clips added after a whole-video effect do not get it; a note appears. [README]
- A whole-video Scale or Move is a separate copy on each clip; each copy's keyframes are edited in its clip's popup. [README]
- A 1.6.0 clip with its own Scale or Move and a whole-video one becomes one combined path when opened: exact at the keyframe times, a straight line between them. [1.6.0]
- Clean audio at full strength reduces background noise without removing it completely; quiet speech (about -32 dB) can lose up to about 2.5 dB at full strength; its cost on weak computers is not measured. [README]
- Apply LUT reads `.cube` (up to 256 points per side and 512 MiB, loaded in the background with a percentage) and `.3dl` and `.csp` (read whole, up to 64 MiB). A 256-point LUT takes about 12 s to prepare for the preview on the development computer; until then the preview shows the picture without it; the export always uses it. [README]
- A missing LUT file stops the export until it is found again, or the export is made without the LUT. [README]
- By default Apply LUT is applied below Change aspect, so the blurred or coloured fill is not graded; a LUT moved above Change aspect in Applied effects grades the fill too. [README]
- If a project is closed while a LUT is still loading, the status bar shows an error and the LUT is applied to a missing target. [README]
- The order of effects cannot be copied from one clip to another; the subtitle lines of a clip are one row in Applied effects; Change speed stays fixed. [README]
- On 360 clips, texts and subtitle lines anchored to the sphere keep fixed rows, draw Enlarge word and Typewriter as plain text, and the 360 export ignores the order. [README]
- Crop is removed: a crop in an older project is dropped on opening, with one status line; Change aspect frames a clip. [README]
- A video without spherical information is always flat; the "Treat as 360° video" switch is removed. [1.3.0, README]
- A media file not yet analysed shows its audio track as "Track 1" until the analysis is done. [README]

360 video, player and preview
- 360 video must be one equirectangular picture (no stereo 3D, cube maps or partial 180° video). Spatial sound turns with the camera's yaw and pitch, not its roll, for a 360 clip with four audio channels, read as first-order ambisonics (assumed channel order). [README]
- A 360 clip with a moving camera exports at about one third of real time. [README]
- A 360 video ignores the format presets and keeps the sphere's own size, and ignores Change aspect, Scale and Move; the flat camera view applies them. [README]
- A 360 video export to MP4 and MOV is marked as 360 video; to Matroska or WebM the marker is written only when the check of the file passes. [README]
- The player's picture subtitles are not shown on 360 video; a picture subtitle already on screen when playback or a paused still starts inside it appears at its next change. [README]
- In the preview, spatial sound waits for its pre-pass before the sound starts; a clip longer than 10 minutes keeps its recorded sound there. [README]
- Very large sources get a preview copy; under Automatic a 1280x720 source never gets one. The preview copy cache is kept under the 4 GB limit set in Settings, oldest copies removed first; the cleanup runs on the interface thread. [2.0.4]

Export dialog and settings
- The Export dialog remembers its choices for the session only, not in the project or in Settings; the video and audio formats are a fixed list of presets. [1.4.0, 2.0.4]

Projects and older versions
- Projects saved by 3.3.0 (format 17) cannot be opened by 3.2.x or earlier. [3.3.0]
- Projects saved by 3.2.0 (format 16) cannot be opened by 3.1.x or earlier. [3.2.0]
- Projects saved by 3.1.0 (format 15) cannot be opened by 3.0.x or earlier; formats 14 and older open as before. [3.1.0]
- Projects saved by 2.3.0 (format 14) cannot be opened by 2.2.0 or earlier; 2.2.0 (format 13) by 2.1.0 or earlier; 2.1.0 (format 12) by 2.0.4 or earlier; 2.0.4 by 2.0.3 or earlier; 2.0.3 by 2.0.2 or earlier; 1.4.0 or later by 1.3.0 or earlier. Older programs refuse these files with a message and leave them untouched. [format history]
- Versions before 1.1.0 drop the saved layout and the recent-projects list when they save their settings. [1.1.0]
- Projects saved with 2.2.0 keep the order set per clip; a 1.3.0 project's 360 switch is dropped when it opens. [2.2.0, 1.4.0]

Screen recorder
- The recorder's Windows and macOS builds are not yet checked on real systems; the picture and sound offset at the start is not measured there. [3.1.2]
- On macOS the computer-sound permission is asked when the recording first starts; until it is given the computer's sound may be silent. [3.1.2]
- On Linux the native Wayland session is refused; when the system does not mark a default sound source, only the default is probed. [3.1.2]
- A recording killed by a crash keeps all but about the last second. [3.1.2]
- At 1080p60 and 4K the recorder may not keep real time (not measured); starting a recording takes a few seconds because the sound sources are opened twice. [3.1.2]

Bullet time, transitions and tracks
- A reverse bullet time is one per clip and lengthens it; its 360 export is slow (measured: a 4 s turn takes 67 s, against 5.4 s at 3840 x 1920); it is not yet checked in a real 360 player; a fast turn steps visibly. [3.3.0]
- A cross dissolve shortens the timeline; music and texts not on a clip keep their time and may overlap a moved clip. [3.3.0]
- Mixed audio tracks can clip: there is no limiter yet; separate audio streams may be missed by players that play only the first stream. [3.3.0]

Open for the Product Manager (not in the README list)
- "Video edits do not move text items" (from 1.3.0): check whether it is still true; not written in the README.

## Consistency checks (RELEASE-CLEAN 3.3.1)
- README: stray "Docs:" line removed from the middle of Known limitations; the format 17 limit moved into the Projects group; the Known limitations keep every real limit (wording unchanged except the removed duplicate). Badges, Latest changes (3.3.0, 3.2.0, 3.1.2), Usage, Community, License and poem unchanged.
- Not compacted in this round: docs/code*.md, docs/architecture*.md, docs/business*.md (owners clean their own), docs/roadmap_tasks.md (Product Manager), docs/roadmap.md (Product Manager rewrites it in RELEASE, so not changed here), docs/workflow.md (not changed this round). Reading all of docs/ (about 1 MB) in one pass was not possible; the next round should do it by owner.
- docs-check: ok.

## Open items (documenter)
- Manual checks 51 to 57 are pending (owner decided on 2026-11-30 to release without them); they stay listed in the README (installers not checked) and in the roadmap Priority 14.
- Video edits and text items: see the hand-off above.
- The `## Index of managed docs` lines are refreshed with `scripts/doc-index.sh` when a managed doc changes.

## Development log
- 1.0.0 to 2.3.0: one entry per development (details in docs/changelog.md); RELEASE-CLEAN 1.6.3 and 2.3.0; POEM 2.0.0; RELEASE 1.6.3 and 2.3.0; coverage badges set by script.
- 3.1.0 to 3.3.0: business, architecture, code and close parts; coverage badges 95.1, 95.0, 95.0, 95.0 (scripts/coverage.sh --badge, no test run); the 3.2.0 and 3.3.0 docs were updated by the owners.
- 3.3.1 code and close (2026-11-30): version set, notices regenerated by version.sh set, changelog 3.3.1 (installer configuration check; Python XML check), roadmap Priority 7 items, no README change.
- 3.3.1 RELEASE-CLEAN (2026-11-30): README Known limitations cleaned (stray line, duplicate format 17 line); this hand-off written; github_page/after release.md with the Documenter section; no version, poem, changelog, roadmap or releases/ change; docs-check ok.
- 3.3.1 consolidation (2026-12-01): changelog 3.3.1 bullets (reorganisation, library updates, verification run with two time-limit tests failing on a loaded machine), roadmap Priority 1 time-limit tests item, README coverage badge 94.6 via coverage.sh --badge; docs-check ok; no version, poem, release or commit change.
- 3.3.1 fix (2026-12-01, version unchanged): download retries on any error (curl --retry-all-errors) in package.sh, fetch-ffmpeg.sh and build.yml after HTTP 618 on the build server; changelog 3.3.1 Fixed and Workflow bullets; roadmap Priority 14 item for cargo-packager and git clone retries; workflow history line for the re-acknowledged build.yml manifest hash; notes index regenerated with doc-index.sh; docs-check ok.
- 2026-12-01 19:36 +0000 RELEASE 3.3.1: release summary added to docs/changelog.md; coverage badge 94.6%; README Latest changes unchanged (3.3.1 has no user-facing change); docs-check ok.
- 2026-12-02 4.0.1 business part: version set to 4.0.1; changelog entry 4.0.1 created (planned REQ-390..402); roadmap: REQ-402 merged into the ffmpeg pin item (Priority 1), REQ-401 installer item (Priority 2), REQ-393..400 LUT generator items (Priority 10), REQ-390..392 project page items (Priority 14); docs-check ok; ai-docs/business.md index ranges match the generated ones (heading names differ only). README not changed (no delivered user-facing change).
- 2026-12-02 4.0.1 architecture part: version already 4.0.1; changelog 4.0.1 Changed bullet (new member, ffmpeg 2026-11-30 pin); roadmap: ffmpeg fallback item (Priority 1), .3dl/.csp layout check, pair-mode estimates and later-scope items (Priority 10); docs-check ok; architecture docs checked by docs-check only (no full read). README not changed.
- 2026-12-02 4.0.1 code part: coverage badge 94.7% (coverage.sh --badge); README: fourth program (LUT generator) in Installation, Usage and the component page, its first-start note and limits, Documentation links, Latest changes 4.0.1, 3.3.0, 3.2.0, ffmpeg badge 9.1; changelog 4.0.1 bullets delivered wording; roadmap: URGENT pin and REQ-390..402 delivered items removed, new future items added; splash summary.txt rewritten (summary-player.txt unchanged: no player change); docs/architecture-packaging.md, architecture-build.md, code-measurements.md ffmpeg 9.1 facts; index of README and roadmap refreshed; docs-check ok.
- 2026-12-02 23:54 +0000 4.0.1 close part: version 4.0.1 consistent (version.sh check); docs-check ok; README Latest changes checked (4.0.1, 3.3.0, 3.2.0, unchanged); workflow history line and changelog Workflow bullet checked; no file changed in this part.
- 2026-12-08 23:14 +0000 4.1.0 business part: version set to 4.1.0 (version.sh set, check consistent); changelog entry 4.1.0 created (planned REQ-403..414: round trip, timer, vignette, audio files histogram, library upgrades, effects list rows); docs-check ok; README and roadmap not changed (no delivered change yet, no future-work items passed).
- 4.1.0 architecture part (2026-12-08): changelog bullet for the architecture; roadmap gets timer over 2 h, timer on 360 clip, winit 0.31 (postponed); docs-check ok; README not changed (no user-facing change delivered yet by the architecture part).
- 2026-12-09 4.1.0 code part (version unchanged): coverage badge 94.2 (coverage.sh --badge); README badges (eframe 0.38, jiff 1.1, ureq 3.6, harfrust 0.16, skrifa 0.50), feature text (LUT round trip, timer, vignette, audio histogram), Latest changes 4.1.0, 4.0.1, 3.3.0 (3.2.0 removed); changelog 4.1.0 bullets (audio Stop, generator size, library upgrades and kept libraries, received LUT folder, project format 18); roadmap: real-display check (P2), LUT second window and old LUT cleaning (P10), audio decode errors (P12), risks R-41-1..4 and ureq aws-lc-rs (P13/P14), tool releases not checked (P14); docs-check ok; version.sh check ok.
- 2026-12-09 08:24 +0000 4.1.0 close part: version.sh check consistent; docs-check ok; README checked (Latest changes 4.1.0, 4.0.1, 3.3.0; poem untouched, 10 verses, no AI/workflow terms); What it is paragraph shortened from 241 to 175 words (200 max); roadmap: stray blank lines between bullets removed after the previous part (no duplicate titles found); README and roadmap diffs checked for half-written sections: none.
