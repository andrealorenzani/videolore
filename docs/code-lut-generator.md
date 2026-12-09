# Code — videolore LUT generator (4.0.1)

Back to the [index](code.md).

**videolore-lut-generator** (`lut-generator/`, crate `videolore-lut-generator`) turns colour settings, or an original and a modified picture, into a LUT file (REQ-393 to REQ-401). It uses the library without audio and speech, uses no network and ships without ffmpeg; the only process it starts is the editor, when a LUT is sent to it ([code-timer-vignette.md](code-timer-vignette.md)).

## Modules

| Where | What |
|---|---|
| `src/grade/` (library) | The pure colour maths: `Tune`, `Range`, `Adjust`, `Colours`, `Grade::apply`; imports nothing from the crate |
| `src/lut/fit.rs` (library) | `Accumulator`, `PairFit`: the colour change of two pictures; `Cell` for trilinear interpolation (also `Lut::sample`) |
| `src/lut/write.rs` (library) | `Format` (`.cube`, `.3dl`, `.csp`), `write_3dl`, `write_csp`; `Lut::from_fn` builds a table |
| `lut-generator/src/app.rs` | State without drawing: picture, settings, undo, export choice and confirmation; `Dialogs` trait (fake in tests) |
| `lut-generator/src/worker.rs` | One thread for reading, fitting, preview drawing and writing |
| `lut-generator/src/picture_io.rs` | PNG and JPEG input within limits (64 MiB, 16 megapixels, upright by EXIF orientation); preview copy of at most 1024 px |
| `lut-generator/src/export.rs` | `table` (pair change, then the settings), forced extension, atomic write |
| `lut-generator/src/ui.rs` | The window: File, Edit and Help menus, picture in the middle, tools on the right |

## How it works
- A slider is -100 to +100 and 0 changes nothing. Order: brightness, contrast, highlights, shadows, ambience (vibrance, half strength on skin hues), saturation, then the nine colour ranges. Luminance of a range moves each channel towards white or black, and more saturation takes a share of the room left: both keep the table smooth enough for interpolation.
- The preview applies `Grade::apply` to every pixel of the small copy; the exported table is made from the settings, never from the preview.
- Pair mode: the displacement `modified - original` is collected on a 65-point lattice; points with no pixel take the average of their neighbours. The settings apply after it.
- Undo: `App::settle` records one step once no pointer button is held, so a drag is one step (200 kept). One preview is drawn at a time; the latest settings are drawn next.
- An existing file is replaced only after the question in the window.

## Tests
`src/grade/tests.rs`, `src/lut/{fit,write}.rs` (the editor's readers are the oracle), `tests/lut_generator_quality.rs` (REQ-400, on the sample picture), `lut-generator/tests/generator.rs` (state with fake dialogs, and the window off screen).

## Known limits
- Quality (REQ-400) is checked for a moderate look; strong settings and clipped colours can differ more than 2 levels (65 points) or 4 (33).
- Colours absent from a pair of pictures are estimates.
- `.3dl` cannot hold a table whose every value is below a quarter of the range (the reader would take another bit depth): the export says so.
- `.3dl` and `.csp` are checked only against the editor's readers, not against other programs.
- No settings file, no splash, no drag and drop of pictures; 16-bit PNG input is reduced to 8 bits.

## Measured (release build, 8 threads, loaded machine)
Preview of the sample 32 ms; fit of a 16-megapixel pair 0.67 s; export at 65 points 73 to 144 ms (`.cube` and `.csp` 7.4 MB, `.3dl` 3.9 MB), at 33 points under 20 ms (about 1 MB, 0.5 MB); on the sample, 1.79 levels at 65 points and 3.26 at 33.
