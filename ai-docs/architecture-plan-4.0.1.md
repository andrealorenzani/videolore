# ai-notes: technical plan 4.0.1 (owner: architect; archived with the 4.0.1 release snapshot)

Requirements: REQ-402 (pin), REQ-390..392 (page), REQ-393..401 (generator). Decisions: ADR-299..310 in architecture-adr-4.0.1.md. Human view: docs/architecture-lut-generator.md.

## Components touched
- packaging/ffmpeg.lock (Linux, Windows pins; macOS unchanged unless Riedl publishes 9.1); scripts/fetch-ffmpeg.sh unchanged.
- src/grade/ (new, pure). src/lut/write.rs (new: write_3dl, write_csp; Lut::write_cube exists). src/lut/fit.rs (new, pure: pair displacement lattice, fill, sample).
- lut-generator/ (new workspace member): main.rs, lib.rs, app, worker, picture_io, export, ui, tests/.
- installer/src/install.rs and cli.rs (Program::LutGenerator); scripts/package.sh; scripts/notices.sh; packaging/windows-installer.nsi; packaging/macos/lut-generator-info.plist; Linux desktop entry in the installer; packaging/notices/ (rust-crates-lut-generator.txt, third-party file).
- scripts/coverage.sh and scripts/feature-coverage.sh (include lut-generator).
- github_page/ (PE only: REQ-390..392; not architecture).
- Cargo.toml: workspace members add lut-generator; image features unchanged in the root (the generator declares its own `image` with png and jpeg).

## Ordered steps for the Principal Engineer (code order; the suite runs once at the end)
1. Pin (REQ-402, ADR-299). Q-A1 answered (a): pin the 2026-11-30 build. Download the 2026-11-30 Linux and Windows archives with the release URLs, record SHA-256, run `ffmpeg -version` on the Linux one, write the pins in packaging/ffmpeg.lock (url, version, sha256, licence, build_scripts, source fields kept consistent). Check whether Riedl publishes a 9.1 macOS build (only then change macOS). tests/ffmpeg_pin.rs (covers: REQ-402). Keep the lock comment; update its "refresh" sentence to say month-end builds.
2. Colour core (REQ-394, REQ-395; ADR-301). src/grade/ (mod.rs types and apply order; hsl.rs helpers; ranges.rs). Unit tests with `// covers:` for REQ-394 (at 0 the picture is unchanged; highlights +100 keeps black; shadows +100 keeps white) and REQ-395 (saturation -100 on red greys red and leaves blue and green; Reset gives back the input).
3. LUT writers (REQ-398 part, ADR-302). src/lut/write.rs: write_3dl, write_csp; tests: round trip through parse_3dl, parse_csp and parse_by_extension for sizes 17, 33, 65 (covers: REQ-398, REQ-300 is existing).
4. Pair fit and sampling (REQ-397, ADR-303). src/lut/fit.rs: Accumulator (add pixel pair, f64), finish (fill, displacement lattice), sample_at(size) -> Lut, apply(rgb). Tests: a +20 brightness pair gives a LUT within 2 levels of the modified picture for the pair's colours (covers: REQ-397); size mismatch refused (in the generator, step 6).
5. Quality (REQ-400, ADR-309): tests/lut_generator_quality.rs on assets/images/lut-generator-sample.png: 65 points within 2 levels, 33 within 4, against the per-pixel grade (covers: REQ-400). If the 33-point target fails, record the measured value and report; do not weaken the test.
6. Generator crate (REQ-393, 396, 399; ADR-300, 304, 306, 307). Cargo.toml (path deps, `videolore` default-features off, image png+jpeg default-features off, rfd xdg-portal, eframe as the editor's features). main.rs with SPDX header; lib.rs; app state (undo, Single/Pair, refusal of size mismatch with both sizes, unreadable file message naming it); worker; picture_io (limits); export (confirm overwrite, atomic write, extension forced); ui (menu, panels, Reset per group). Tests in lut-generator/tests with fakes (covers REQ-393, 396, 397 refusal, 398 export refusal and confirm, 399).
7. Installer and packaging (REQ-401, ADR-308): Program::LutGenerator, CLI list, NSIS section, pkg component and plist, Linux desktop entry and AppImage entry, package.sh product, notices (rust-crates-lut-generator.txt via scripts/notices.sh). Installer tests extend the choice-to-file-list test (covers: REQ-388 extended, REQ-401). The generator's package must not contain ffmpeg.
8. Page (REQ-390..392; PE): github_page/index.html: image left-aligned beside the screen recorder text (github_page/images/videolore-screen-spy.png), a button per "More in this release" item with a popup (close button and Escape), the timeline of "Evolution of this project" scrolled to its end. Page test: the picture is among published files and every item has its button (covers: REQ-390, REQ-391; REQ-392 by the test of the scroll position logic if it exists, else by a documented manual check and reported).
9. Commit the untracked sample and page picture with the development (R-LG3): assets/images/lut-generator-sample.png and github_page/images/videolore-screen-spy.png. Commit once at the end (rule 9).
10. Suite (rule 7): cargo fmt --check; clippy -D warnings; cargo test; scripts/coverage.sh --fail-under 85; scripts/feature-coverage.sh (100 %). Report line coverage (one decimal) and feature coverage.

## Test strategy (summary)
- Pure math: unit tests with exact expectations (black, white, mid grey, pure red, skin-like hue).
- LUT: writer round trips with the editor's own parsers; pair fit against a known linear change; quality against per-pixel grade on the sample.
- Generator state: undo steps, size refusal, unreadable picture, overwrite confirm, export refusal (fakes); no display needed.
- Packaging: lock test, installer choice test, package test of the zip contents (no ffmpeg in the generator package).

## Measurements to report (PE, NFR in architecture-nfr.md)
- Preview update after a slider change (1024 px copy): target <= 100 ms (ESTIMATE).
- Pair fit for two 16 MP pictures in release: <= 2 s (ESTIMATE).
- 65-point export time and file sizes (cube, 3dl, csp).
- Installer size increase with the generator (per platform).
- 33 and 65 point quality numbers (max channel error on the sample).

## Risks for this development
- R-A1 BtbN retention: the 11-30 build may also go; the lock test and the future mirror decision (Future work).
- R-A2 the ffmpeg version change (9.0.2 to 9.1 line) can alter the export; PE runs the golden argv tests and reports.
- R-A3 3dl and csp orderings tested only against the editor's own parsers (R-LG6).
- R-A4 the batch is large (R-LG5): steps 1 to 5 are independent of the generator UI; the pin ships first in the batch; if the batch cannot be finished at once, the PE reports which REQs are done (no partial REQ marked implemented).
- R-A5 ambience and highlight constants are judgement calls: the acceptance tests fix the sign and the endpoints only (R-LG2).
- R-A6 installer grows by the generator binary (estimate 5 to 10 MB per platform, unmeasured).
