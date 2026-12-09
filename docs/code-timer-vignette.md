# Timer, vignette, audio in the player and the LUT round trip (4.1.0)

Part of [Code](code.md). Requirements REQ-403 to REQ-414.

## Timer (REQ-406 to REQ-408)
A timer is a text item with `TextItem.timer: Some(TimerSpec)`, so it is placed, resized, ordered, saved and exported like any text.

| Part | Where |
|---|---|
| Pure rules: labels `mm:ss`, parsing, limits (2 hours), the pieces of time with one label | `src/timer.rs` |
| One ASS event per piece (the fade at zero is a `\t` alpha change) | `src/text/events.rs:timer_events`, `src/text/timing.rs` |
| Add, edit, the popup | `src/app/texts.rs:add_timer`, `timer_popup`; `src/ui/text_popup.rs` |

`TextItem.text` of a timer is the widest label it shows (`sync_timer_text`), so the size that fits the box is the same for every second.

## Vignette (REQ-409 to REQ-411)
`Clip.vignette: Option<Vignette>`. It is a row of the effect order (`Row::Vignette`), by default just below Fade, on the composed output frame (after the 360 projection).

| Part | Where |
|---|---|
| Settings, ellipse geometry, the two grey masks, mask files (cached) | `src/vignette.rs` |
| Filters: multiply by the dark mask, then screen with the light mask; alpha untouched | `src/render/vignette.rs` |
| Apply, change, remove (one undo step each) | `src/app/vignette.rs` |
| Popup and the circle with its handles on the preview | `src/ui/vignette_popup.rs`, `src/ui/vignette_box.rs` |

The masks are PNG files written into ffmpeg's working folder by `render::write_command_files`, read by the `movie` filter. A neutral vignette (0 and 0) adds no filter, and a project without one renders with the same arguments as before.

## Audio files in the player (REQ-412, REQ-413)
A file without a picture is held in `PlayerState.sound` instead of the one-clip project. `Preview::play_sound` decodes it with one ffmpeg process into the same `AudioBuffer`, device and clock as a video's sound; the buffer remembers the last 2048 frames played. `player/src/spectrum.rs` turns them into 32 bars (own radix-2 FFT, Hann window, 40 Hz to 16 kHz on a logarithmic scale, floor -80 dB). The bars keep their values on pause and empty on Stop. The Stop button, no Audio and Subtitles menus and no Take screenshot mark the audio state.

## LUT round trip (REQ-403 to REQ-405)
`src/handoff/` is shared by the editor and the generator: `message` (`{"v":1,"kind":"picture"|"lut","token":"<16 hex>"}`, at most 4 KiB), `inbox` (private folder `<cache>/videolore/handoff/<program>/inbox/`, payload then message, each written whole), `lock` (a held file lock means "open"). `Link::send` writes only when the other program is open or installed next to this one, and starts it when it is not open. No path is ever read from a message.

- Editor (`src/app/handoff.rs`): "Send frame to LUT generator" draws the picture at the playhead on a thread (`Preview::grab`) without the clip's own Apply LUT. A LUT coming back is parsed, copied to `received/generator-<hash>.cube` in the permanent per-user data folder (not the cache) and set on the clip of that token (one undo step); with no such token it goes to the Apply LUT favourites. `videolore --handoff <message>` is how the generator starts the editor.
- Generator (`lut-generator/src/app.rs`, `worker.rs`): the picture received becomes the main picture; "Send LUT to videolore" sends the `.cube` at the chosen size with the token of that picture.

## Project format 18
Adds `Clip.vignette` and `TextItem.timer`, both written only when used. Older files open unchanged; 4.0.x refuses a format 18 file as newer.

## Tests
`src/timer.rs`, `src/vignette.rs`, `src/handoff/tests.rs`, `src/app/v41_tests.rs`, `src/app/handoff/tests.rs`, `src/project/v18_tests.rs`, `tests/ffmpeg_integration/v41.rs`, `tests/dependencies.rs`, `player/src/{spectrum,tests,ui_tests}.rs`, `player/tests/ffmpeg.rs`, `lut-generator/tests/generator.rs`.
