# ai-notes: technical plan 4.1.0 (planned; owner: architect; index in ai-docs/architecture.md)

Decisions: ai-docs/architecture-adr-4.1.0.md (ADR-311..320). Requirements: docs/business-timer-vignette.md (REQ-406..411), docs/business-lut-generator.md (REQ-403..405), docs/business-player.md (REQ-412, 413), docs/business-platforms.md (REQ-414).

## Components touched
| Part | Change | Where |
|---|---|---|
| Project | format 18 (fields timer, vignette) | src/project.rs, src/project/v18_tests.rs |
| Text items | timer kind; popup; Add Timer row | src/text.rs, src/timer.rs (new, pure), src/text/events.rs, src/ui (timer popup), src/effect_order.rs |
| Clip effects | Vignette row after Apply LUT; popup; circle handles on the preview | src/timeline.rs (Clip.vignette), src/vignette.rs (new, pure), src/render/steps.rs and graph.rs (mask step), mask PNG prepared in the work folder as the LUT preparation step (src/lut/store.rs pattern), src/app (popup), src/ui (circle) |
| Handoff | new module for both programs | src/handoff/{mod,message,inbox,lock}.rs (new); src/siblings.rs (reused); src/lib.rs (`--handoff` argument) |
| Generator | Send LUT to videolore; receive frame; lock | lut-generator/src/handoff.rs (new), app, worker (LUT export to the inbox), ui |
| Editor | Send frame; receive LUT | src/app/handoff.rs (new), src/ui (Apply LUT popup buttons), tick |
| Player | audio-only files; histogram panel | player/src/spectrum.rs (new, pure), player/src/app.rs, player/src/ui.rs, player/src/playlist.rs (probe result) |
| Libraries | upgrades (ADR-319) | Cargo.toml (workspace and members), Cargo.lock, migrations in src/, player/, screen-spy/, installer/, lut-generator/ |

## Ordered steps for the Principal Engineer
1. Library upgrade first (ADR-319): `cargo update` (refreshes the index), Cargo.toml requirements for eframe 0.38.0, harfrust 0.16.2, skrifa 0.50.0, serde 1.0.230, serde_json 1.0.157, ureq 3.6.0, jiff 1.1.0, syn 3.0.10 (dev), then `cargo update -p` for the transitive list. Migrate the API in every member. Re-run `cargo update --dry-run --verbose`: only the kept items (winit, ffmpeg pin) may remain. Regenerate notices (scripts/notices.sh). Write the list of upgrades and the kept items with reasons into the changelog entry (REQ-414).
2. Project format 18 (ADR-311): `SCHEMA_VERSION` 18, fields `TextItem.timer` and `Clip.vignette` with defaults not written; tests: 17 loads unchanged, 18 round trip, 19 refused, golden argv unchanged for projects without the new fields.
3. Timer (ADR-312): `src/timer.rs` pure (mm:ss label, countdown and growing events, zero fade, 7200 s limit); text events kind; Add Timer row after Add Text (REQ-406) with the popup (mode, set time, font, colour, size, fade switch: one undo step each). Tests `// covers: REQ-406`, `REQ-407`, `REQ-408`: label and event unit tests, the 75 min case, the 01:30 to 01:29 case, zero fade tag present only with the switch on.
4. Vignette (ADR-313, ADR-314): `src/vignette.rs` pure (radii, smoothstep, masks as 8-bit grey buffers, PNG bytes through `image` png); Clip field; row after Apply LUT (REQ-409) with drag, right-click and whole-video copies (REQ-147); popup with Dark edge, Bright centre, Softness, Keep circle (REQ-410, 411); the circle drawn on the picture with centre and handles (REQ-096 pattern). Render: mask step after the LUT step, in RGB; preview and export use the same step; in a spherical 360 export the mask step runs after the projection (Q-A4 decided, ADR-314). Tests: REQ-409 per-clip change (graph text), REQ-410 geometry (Keep circle gives equal radii, ellipse otherwise), REQ-411 formula (0/0 identity; softness 0 gives a sharp step; pixel tolerance 2 levels per channel on a test frame, assumption).
5. Player audio files and histogram (ADR-318): probe decides audio-only; playlist takes audio files; the audio-only playback (PE checks the preview; adds an audio-only branch only if needed); `player/src/spectrum.rs` FFT and band mapping (pure); histogram panel in the picture area; hidden 360, subtitles, Audio menu and screenshot for audio. Tests: REQ-412 (list order mixed audio and video; screenshot not offered; Play, seek, volume state), REQ-413 (440 Hz tone peak in the band around 440 Hz; silence empty; pause freezes; Stop empties).
6. Handoff (ADR-315..317): `src/handoff/` message, inbox, lock (pure parts tested; file parts tested in a temporary folder); editor: Send frame (the picture without the clip's own Apply LUT, Q-A2; worker encodes PNG, inbox, start if not open and installed), receive (tick, `--handoff` argument, copy to the received folder, LUT path, one undo step; a LUT with no pending send goes to the Apply LUT favourites with a status line, Q-A3); generator: lock, inbox, Send LUT (writes `<token>.cube` and `<token>.json`, starts the editor if not open and installed). Tests `// covers: REQ-403`, `REQ-404`, `REQ-405`: pending token to clip; picture sent without the clip's Apply LUT; no-token LUT kept as a favourite with the status line; unknown token message; both-not-installed message; open detection with a held lock (test process holds the lock); message names with a path separator refused; JSON over 4 KiB refused; no new file outside the inbox.
7. Packaging: no new program; the generator package and the editor package need no change (siblings found in the same install folder, ADR-315). Check the installed layout on the three systems in the RELEASE checks only.
8. Hand the code to the quality suite (rule 7): one run at the end.

## Test strategy (4.1.0)
- Unit tests in the library for pure modules (timer, vignette, handoff message, project 18); fixtures in tests/ for the handoff folders (temporary directories, the lock held by a child test thread).
- Golden: the argv and graph of projects without timer, vignette, handoff: identical to 4.0.1 (GATE, ADR-319 risk).
- Quality: vignette formula on a test frame (2 levels per channel, assumption); harfrust and skrifa upgrades checked by the existing text golden tests (positions within the current tolerance, else the reason is written in the changelog).
- Feature coverage: every REQ-403..414 with `// covers:` in the tests named above.

## Measurements to report (PE, not gated unless stated)
- Frame send: PNG encode of the preview still at 1920x1080 on the worker (ms); UI frame time during the send (GATE: 200 ms).
- Vignette: mask generation at 1920x1080 (ms); export time of one clip with and without a vignette (target: within 10 %, ESTIMATE).
- Histogram: CPU share of the player during audio playback (target at most 5 % of one core, ESTIMATE, R-41-3).
- Upgrades: quality suite result, changed text positions (if any), binary size change of each program (ESTIMATE: no more than 5 %).

## Security (4.1.0; rules in architecture-security.md)
- Handoff messages carry only a version, a kind and a token; file names are built from the token and a fixed extension; no path in a message. A start argument is accepted only if it is a file in the receiver's own inbox (canonical path inside the inbox, name pattern `^[0-9a-f]{16}\.(json|png|cube)$`).
- Limits: JSON 4 KiB (read_limited), PNG as ADR-316 (64 MiB, 16 MP, 512 MiB decoder), LUT as lut::parse (256 points, 512 MiB).
- Sibling start: absolute path of the sibling file in the install folder, one argument, no shell, no environment from the message. Missing program: a message only.
- Masks and frames live in the private work folder (0700) and the handoff folders (0700); removed after use or at the next start.
- No network, no ffmpeg in the handoff; no unsafe. Timer text: digits only.
- The player's audio decode goes through the existing ffmpeg runner (protocol whitelist, job scheduler).

## Risks (4.1.0)
- R-41-1 library upgrade large; the eframe 0.38 migration may change visible behaviour (mitigation: upgrade first, manual pass of preview and export and of the three programs; if impossible, keep 0.37 with a written reason).
- R-41-2 frame send of a large picture slow (mitigation: preview still size; worker thread).
- R-41-3 histogram CPU during audio playback (mitigation: 2048-sample FFT at the UI tick only, not per audio callback).
- R-41-4 timer minutes above 59 look odd (MINOR, stated in the business).
- R-41-5 vignette mask cache memory (mitigation: 16 entries, PNG on disk).
- R-41-6 harfrust 0.16 changes text shaping and so positions of existing texts (mitigation: golden text tests; a visible change must be reported).
- R-41-7 both programs start at the same time in a round trip (mitigation: the inbox is read at start and on every tick; the file is removed only after use; a duplicate name is ignored).
- R-41-8 the 2 h timer cap (TECHNICAL) may be too short for some users (Future work: a second event scheme).

## Questions (decided by Andrea at REFINE 2026-12-08; none open)
- Q-A2 (decided, option a): the picture sent to the LUT generator is the picture without the clip's own Apply LUT, other effects as shown (the received LUT replaces that clip's LUT, so it is built from the ungraded picture).
- Q-A3 (decided, option b): a LUT that comes back to an open editor with no pending send is kept in the Apply LUT favourites (REQ-294) with a status line.
- Q-A4 (decided, option a): in a 360 export to a spherical (equirectangular) file the vignette is applied after the projection, fixed to the stored frame, as the LUT. Flat video is the same.

## Future work (planned for later, see architecture-risks.md)
- NSIS 3.09, appimagetool 1.9.1, the appimage runtime 20251108 and cargo-deny 0.20.2 not checked against newer releases at PLAN; whisper.cpp version inside whisper-rs-sys not checked.
- winit 0.31 (beta at PLAN) when stable: follows eframe.
- A timer longer than 2 h (R-41-8).
- Settings for the generator's handoff (none in 4.1.0).
