# Architecture: the LUT generator (planned, 4.0.1)

Part of [Architecture](architecture.md). Requirements: [LUT generator](business-lut-generator.md) (REQ-393 to REQ-401), [installation](business-install.md) (REQ-402). Decisions: [ADR-300 to 310](architecture-decisions.md#planned-in-401-adr-299-to-310). Module graph and flows of the editor: [code-architecture](code-architecture.md).

## Overview
`videolore-lut-generator` is a fourth program of this repository (own window, own menu entry), built beside the editor, the player and the screen recorder. It turns a picture into a LUT file that the editor applies with Apply LUT, either from the colour tools (Tune image, Colour) or from a before and after pair. It never runs `ffmpeg` and needs no network.

## Components
| Part | Where | Role |
|---|---|---|
| Colour core | `src/grade/` (pure) | `Tune`, `Colours` (nine ranges), `Grade::apply`: the per-pixel grade, fixed order (ADR-301) |
| LUT writers | `src/lut/write.rs` (pure) | `.3dl` and `.csp` writers; `.cube` is the existing `Lut::write_cube` |
| Pair fit | `src/lut/fit.rs` (pure) | displacement lattice from (original, modified) pixels, fill, sampling at 17, 33, 65 (ADR-303) |
| Parsers (oracle) | `src/lut/mod.rs` | `parse_by_extension`, `parse_3dl`, `parse_csp`: the editor reads what the generator writes |
| Generator app | `lut-generator/` | `app` (state, undo), `worker` (one thread, latest-only renders), `picture_io` (PNG, JPEG, limits), `export` (atomic write, overwrite confirm), `ui` (menu, picture, right panels) |

Dependency rules: `grade`, `lut::write` and `lut::fit` import nothing from the application; the generator imports the library without audio and speech (as the screen recorder does).

## Main technical decisions
- **Separate program in this repository**, not an editor effect and not a separate repository (ADR-300).
- **Single picture:** the LUT is the grade sampled on the lattice; the preview is the exact per-pixel grade on a copy of at most 1024 px (ADR-302).
- **Pair:** the generator fits a displacement field (modified minus original) on a 65-point lattice; empty nodes are filled from their neighbours; the LUT is original plus displacement. Tune and Colour apply after the pair (ADR-303). Known limit: colours outside the pair are estimated (see risks).
- **Formats:** `.cube` (default), `.3dl`, `.csp`; sizes 17, 33, 65 (default 33); 3D only (ADR-302). Values are 16-bit in memory; `.3dl` is 12-bit by its format (ADR-305).
- **Threads:** UI thread plus one worker with latest-only renders; no async runtime (ADR-304).
- **Picture input:** PNG and JPEG; `image` with `png` and `jpeg` features, JPEG by `zune-jpeg` (ADR-306).
- **Packaging:** fourth program in the unique installer (ticked by default), in each per-program download and in the Linux AppImage; no splash; no ffmpeg in its package (ADR-308).
- **Colour basis:** ambience is vibrance (protects skin tones and strong colours); colour ranges are feathered in hue and ignore greys; highlights and shadows are luminance-weighted without a blur radius (ADR-310).

## Round trip with the editor (4.1.0, planned)
- The generator receives the editor's picture (REQ-403) and sends its LUT back (REQ-404) through files in a private folder, with a lock that says whether each program is open; a closed installed program is started (REQ-405). No network. Design: [round trip](architecture-round-trip.md) (ADR-315 to 317).
- The generator adds one lock file and one inbox folder, the `handoff` module of the library, a worker export into the inbox and a "Send LUT" button; no new crate.

## Requirements at a glance
| REQ | Area | Component |
|---|---|---|
| 393 | main section, sample, Import image… | app, ui |
| 394 | Tune image | grade |
| 395 | Colour ranges | grade |
| 396 | live update, undo, precision | app, worker, grade |
| 397 | pair of pictures | lut::fit, app |
| 398 | export `.cube`, `.3dl`, `.csp` | lut::write, export |
| 399 | PNG and JPEG input, refusal | picture_io |
| 400 | quality 65 and 33 points | tests/lut_generator_quality.rs |
| 401 | three systems, installer choice | installer, packaging |

## Non-functional targets (planned, see NFR)
- The window answers within 200 ms per frame while a render, a fit or an export runs.
- Preview after a change of a 1024 px copy: 100 ms or less (ESTIMATE).
- Pair fit of two 16 MP pictures: 2 s or less (ESTIMATE).
- Quality: 65 points within 2 colour levels per channel, 33 points within 4, on the sample (REQ-400).
- Memory: a pair of 16 MP pictures held as RGB8 and the lattice stay under 200 MB (ESTIMATE).

## Security
Pictures and the output path are user input and the pictures are untrusted: file size at most 64 MiB, pixels at most 16,000,000, decoder allocation at most 512 MiB; unreadable files are refused with their name; the output extension is fixed by the chosen format; overwriting needs a confirmation; writes are atomic. No process, no network, no shell. Details: [security](architecture-security.md#lut-generator-planned-401).

## Tests
Unit tests of the pure parts with `// covers:` for each REQ; round trips through the editor's parsers; the pair test with a known change; the quality test on the sample picture; generator state tests with fakes; packaging and installer choice tests; the ffmpeg pin test (REQ-402). Coverage gates as for the other programs (ADR-309).

## Dependencies added
- `image` 0.25.10 for the generator with `png` and `jpeg` (JPEG decoder `zune-jpeg` 0.5.15: MIT OR Apache-2.0 OR Zlib). Reason: PNG and JPEG reading with limits; no other new crate (see [dependencies](architecture-dependencies.md)).
