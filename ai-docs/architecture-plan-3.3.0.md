# ai-notes: PLAN 3.3.0 (2026-11-29; target 3.3.0 named by the command; planned, not built; owner: architect)

Requirements: REQ-378..382 (bullet time), REQ-383..385 (transitions), REQ-386..387 (added audio tracks, amend REQ-340), REQ-388..389 (installer). Decisions of Andrea at REFINE 2026-11-28 in force: Q-BT1 (a) the turn is written into the 360 export; Q-IN1 macOS (a) .pkg with component page, Linux (a) graphical installer with choice page, no terminal. ADRs: architecture-adr-3.3.0.md (ADR-285..298).

## Verified facts (read-only, development machine, ffmpeg from the system: `ffmpeg -h filter=...`)
- `v360` pitch option range is -180 to 180; `tpad` has `clone` (stop_mode); `fade` has `color`; `amix` has `normalize`; `acrossfade` has curve1/curve2 (tri = linear); `xfade` exists. The pinned 9.0 build is checked by the PE (packaging/ffmpeg.lock).
- Project format is 16 (SCHEMA_VERSION in src/project.rs; 3.2.0 built). 3.3.0 writes 17.
- Clip model: `src/timeline.rs` `Clip` (fade_in/fade_out flags, speed, audio_track); render graph in `src/render/graph.rs`, segments in `src/render/segments.rs`; camera maths `src/camera.rs` (POV path, limits pitch ±90 for the path); 360 export `v360` command file (`sendcmd`) in the render graph.
- Packaging: `scripts/package.sh` (cargo-packager 0.11.8 for Windows NSIS and macOS app, hand-built AppDir + appimagetool for Linux, hdiutil for dmg); `packaging/windows-player.nsi`; `ffmpeg::bundled_dirs` in src/ffmpeg.rs (bundled next to the executable, then macOS bundle folders).

## Components touched (new or changed)
| Component | Change | Req |
|---|---|---|
| `src/timeline.rs` (Clip) | `bullet`, `dissolve_in`, `fade_in_colour`, `fade_out_colour`, `added_tracks`; `len`, `to_timeline`, `to_src` piecewise | 378..387 |
| `src/bullet.rs` (new, pure) | five pieces, time maps, footage checks, turn values | 378..382 |
| `src/camera.rs` | turn term added to the path in output time; pitch wrap | 380..382 |
| `src/project.rs` (+ `v17` tests) | SCHEMA 17, write 17, load 1..17 | 029, 378..387 |
| `src/render/segments.rs`, `graph.rs` | bullet pieces, fade colour, mix and separate streams, dissolve joins (ADR-290) | 378..387 |
| `src/export/choice.rs`, `format.rs` | separate streams and container check; never stream copy | 387 |
| `src/app/` + `src/ui/effects.rs` | popups: Reverse bullet time, Fade colour, Type (dissolve), Add track; greyed reasons; one undo each | 378..386 |
| `player/` | Audio menu lists the separate streams (already lists streams: check) | 387 |
| `src/ffmpeg.rs` | shared ffmpeg folder in `bundled_dirs` (ADR-295) | 388 |
| `installer/` (new workspace member, GUI) | Linux installer, install record, uninstall | 388, 389 |
| `packaging/windows-installer.nsi` (new), `scripts/package.sh` (staging, pkgbuild, productbuild, zip) | unique installers, per-program zips | 388, 389 |
| `.github/workflows/build.yml`, `installer-config.yml` | matrix, silent install checks | 388, 389 |
| `scripts/coverage.sh`, `feature-coverage.sh` | include `installer` | 7b |

## Ordered steps for the Principal Engineer (tests written with the code; suite run once at the end)
0. **Format 17 and model.** SCHEMA 17, every save writes 17, new fields skipped at default; `Clip` fields as in the table; validation rules (colour hex, track ordinal < file tracks, at most 8 added tracks, bullet values in range). Tests: `project` v17 round trip, 16 read, 18 refused unchanged (REQ-029).
1. **Fade colour (REQ-385).** Popup Colour in Fade IN/OUT; `fade` gets `color=` only when not black; whole-video copies; undo. Tests: argv golden for default black unchanged (existing golden tests); a real ffmpeg test: fade in from white gives white first frames, fade out into red gives red last frames (tests/ffmpeg_integration/v33.rs).
2. **Added tracks, mix (REQ-386).** Popup Add track list (only with a multi-track file), Mix or Separate, volume 0 to 100 %; mix chain with `amix normalize=0`. Tests: unit (choice, limits, undo), real ffmpeg (track 2 at 50 % mixed: gain 0.25 law; within 0.5 dB of the law); preview plays main + mixed only.
3. **Separate streams (REQ-387).** One output stream per separate ordinal, silence elsewhere, `-metadata:s:a:k language=`; never stream copied; container check (MP4, MOV, MKV, WebM: refusal message where a muxer refuses). Tests: real ffmpeg, streams count and languages in MP4 and MKV (and WebM if allowed); player Audio menu lists both (player test).
4. **Bullet model (`src/bullet.rs`, pure).** Pieces, `Map` (source↔timeline), footage checks, turn values (yaw right, pitch up, wrap ±180), rounding to micros. Unit tests: REQ-378 ranges and refusals (3 s on frame 2 s), REQ-379 speed 0 at the frame and 1 at the ramp starts (samples), REQ-380 yaw 90 at a quarter, pitch over the top once, both end at the start view (±1°).
5. **Bullet in the timeline.** `Clip::len` extra D+R+L; `to_timeline`/`to_src` piecewise; split and trim refusals; merge never; one undo "Reverse bullet time"; greyed on flat clips with "Only for 360 videos"; speed must be 100 %. Tests: REQ-378 acceptance (popup defaults, undo, refusal), REQ-379 length extra.
6. **Bullet render (preview and flat export).** Pieces through `setpts` expressions, hold with `tpad=clone`, silent effect audio, still-frame requests mapped through the same `Map`. Tests: REQ-379 and REQ-381 real ffmpeg: three sample times (before the frame, the frame, after) equal in preview still and in the export; output length equals the model's length within one frame.
7. **Camera turn and 360 export (REQ-380, REQ-382).** Turn term in `camera.rs`; command file per output frame during the hold (cap 60/s for the turn only); the same yaw and pitch on the whole sphere in the 360 export (Q-BT1 a); output keeps the spherical marker. Tests: unit (sum with the path, wrap), real ffmpeg: 360 export is still 360 (marker), the view at a quarter turn is yaw 90 (sampled by a fixed-view export). PE records the export time of a 4-second turn at 1080p and 4K (NFR).
8. **Cross dissolve (REQ-383, REQ-384), decided at REFINE 2026-11-29: option (a), overlap.** Type popup and greyed reasons; `Clip.dissolve_in` on the incoming clip; timeline starts computed by one function with the overlaps (the incoming clip starts at the outgoing clip's end minus the length; the fade-out and fade-in of that boundary are replaced); `xfade` and `acrossfade` join each pair before the concatenation (ADR-290); length clamped with the REQ-274 rule; never merged or stream copied; one undo. Tests: REQ-383 middle of a 1 s dissolve (picture mix within 2 levels, sound half level each); timeline length = sum of lengths minus the overlaps (test of three clips, two dissolves); later clips and their items move with the clip; undo restores the fade through colour; a trim below the dissolve length clamps it.
9. **Installer staging (REQ-389, REQ-388 part 1).** `scripts/package.sh` stages `stage/<program>/` and `stage/ffmpeg/` per target; per-program zips for Windows and macOS (ADR-296); the Linux per-program AppImage and tar.gz keep their layout (their own ffmpeg). `ffmpeg::bundled_dirs` shared folder (ADR-295; unit test of the lookup order). Tests: unit for the lookup order; `installer-config.yml` checks the stage layout.
10. **Installer: Linux GUI (`installer/`, REQ-388).** Choice, progress and done pages; payload manifest (SHA-256) check; safe paths; install record; desktop entries, icons, mime for chosen programs; uninstall mode; CLI `--install <programs> --target <dir>` for CI. Tests: unit (manifest, safe paths, file list, record, desktop text), CLI silent install into a temporary folder and uninstall (test in `installer/tests/`); `installer` in coverage and feature-coverage scripts.
11. **Installer: Windows NSIS and macOS pkg.** `packaging/windows-installer.nsi` (sections, shared ffmpeg, Apps uninstall entry removing installed programs only); `pkgbuild` ×4 and `productbuild` with the distribution file (choices default selected). CI: silent NSIS install of all sections; `pkgutil --expand` on macOS. Tests: `installer-config.yml` static checks; CI install jobs.
12. **Release notes and downloads.** Release names per ADR-296 for the page (github_page) and README (documenter); the README gives the first-launch steps per installer (Gatekeeper for the pkg, SmartScreen, Linux "allow executing").

## Assumptions (A-3.3-n)
- A-3.3-1 Initial and final lengths are source footage; the slowing and the speeding take twice their length on the timeline (linear speed). Reason: the user's sentence. PM to amend the "timeline seconds" key decision of docs/business-bullet-time.md.
- A-3.3-2 Bullet time needs speed 100 % (not in the business text: PM to confirm at STATUS).
- A-3.3-3 Added track volume uses the clip volume law (0.25 gain at 50 %); PM to amend REQ-386's "within 0.5 dB" acceptance.
- A-3.3-4 Separate tracks are one stream per source track ordinal in the project; per-clip streams rejected.
- A-3.3-5 Per-program downloads for Windows and macOS are zips of the program folder (REQ-389 "executables"); Linux per-program files unchanged.
- A-3.3-6 macOS pkg installs in the system domain (/Applications, administrator password, as every pkg of this kind); Windows per user.
- A-3.3-7 The three programs and the shared ffmpeg come from one `ffmpeg.lock` entry per target (checked by the PE in packaging).

## Risks (R-BT, R-XD, R-AT, R-IN)
- R-BT1 The 360 export of a turn costs one `v360` command per frame of the hold (75 to 100 ms per command at 1080p, measured before): a 4-second turn may add tens of seconds. Measure; fallback overlay shift for Horizontal (ADR-287).
- R-BT2 Long slowing or speeding parts make the clip much longer (the popup shows the new length; the release notes say it).
- R-BT3 One effect per clip may disappoint (release notes).
- R-BT4 Yaw steps at fast turns: a 0.5 s turn at 30 fps steps 24 degrees per frame; the acceptance "within 1 degree" holds at the ends, not between frames. Stated to Andrea in the release notes.
- R-BT5 `v360` pitch beyond ±90 may render oddly on the pinned build: the PE checks the over-the-top turn on the pinned build; fallback: yaw plus 180 at the zenith.
- R-XD1 Cross dissolve shortens the timeline by its length (Q-XD1 answered (a)): REQ-383 wording to amend (PM); items placed by absolute time (music, texts not on a clip) keep their time while clips move: a music clip can then overlap a moved clip (PM and PE to check the rule at build).
- R-AT1 WebM with several audio streams may be refused by the muxer (REQ-387 message).
- R-AT2 Separate tracks change the Audio menu of the player (more entries).
- R-IN1 Linux installer is an AppImage: the same one-time "allow executing" step as the programs; the README says so.
- R-IN2 macOS pkg is unsigned: Gatekeeper refuses on double-click; the README gives the right-click Open step. macOS install needs an administrator password.
- R-IN3 The shared ffmpeg lookup changes where a program finds ffmpeg: a regression test per lookup order is mandatory (ADR-295).
- R-IN4 Projects of 3.3.0 are refused by 3.2.x (format 17): the release notes say so (as 16 for 3.2.0).
- R-FC1 `fade` with `color` on yuv pictures: colour rounding; the test checks the first frame within 2 levels of the colour.

## NFR and security targets (3.3.0)
- Installer: payload copied and checked in at most 60 s on an SSD (ESTIMATE); window reacts within 200 ms per frame while copying (the same gate as the editor, copy in a worker thread); installer AppImage size ESTIMATE 100 to 160 MB (CI measures it).
- Bullet time: preview still latency within the 360 gate (700 ms for an 8K copy); export time of a 4 s turn at 1080p and 4K recorded (no gate yet, R-BT1).
- Format 17 read cap unchanged (96 MiB from format 11).
- Security: expressions built from validated numbers only; colours validated as `#RRGGBB`; no new unsafe code; installer network-free; manifest SHA-256 (sha2, existing crate); no shell; installers unsigned (decided).

## Test plan (summary)
- Unit: `bullet`, `timeline` (Clip, len, maps, refusals), `project` v17, `camera` turn, `ffmpeg` lookup order, `installer` pure parts.
- Real ffmpeg (tests/ffmpeg_integration/v33.rs): fade colour pixels, mix gain, separate streams per container, bullet preview = export at three times, 360 marker kept, turn angle sampled.
- Golden: argv of projects without 3.3.0 features unchanged (render/golden_tests.rs).
- Installer: unit, CLI silent install and uninstall in a temporary folder; CI: NSIS silent install, `pkgutil --expand`, installer-config checks.
- Coverage ≥ 85 % line; feature coverage 100 % (`// covers: REQ-378..389`, REQ-388/389 covered by installer tests and the config checks).

## Future work (for the command)
- Q-XD1 answered by Andrea at REFINE 2026-11-29: (a) overlap, timeline shorter by the dissolve length, all footage kept (ADR-290). Step 8 is final.
- PM: amend REQ-383/384 (decided overlap: the timeline gets shorter by the dissolve length, all footage kept; items placed by absolute time keep their time), REQ-378/379 (initial length = source footage, twice on the timeline; speed 100 %), REQ-386 (law), REQ-389 (per-program zips), the macOS admin prompt in REQ-388.
- Manual checks 51 to 55 (business-verification) stay pending; add one for the installer's uninstall and one for the Linux installer's first run.
