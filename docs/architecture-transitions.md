# Architecture: cross dissolve and fade colour (3.3.0, planned)

Part of [Architecture](architecture.md). Requirements: [cross dissolve and fade colour](business-transitions.md) (REQ-383 to REQ-385); fades today: [effects](architecture-effects.md#fade-inout). Decisions: [ADR-290 and 291](architecture-decisions.md#planned-for-330-adr-285-to-298).

## Fade colour (REQ-385, planned)
- Each Fade IN starts from a colour and each Fade OUT ends in a colour; the default is black, so existing projects render the same command.
- The colour is stored per side on the clip (`fade_in_colour`, `fade_out_colour`, `#RRGGBB`, validated). The picture fade passes it to the ffmpeg `fade` filter as `color`; the sound fade is unchanged.
- A whole-video fade copies its colour to the first clip's start and the last clip's end.

## Cross dissolve (REQ-383, REQ-384, planned)
- A boundary with a fade on both sides has a **Type**: Fade through colour (default) or Cross dissolve. Otherwise the choice is greyed out with the reason.
- The two clips **overlap by the dissolve length** (Andrea's decision, 2026-11-29): all footage is kept, the timeline gets shorter by that length, and the clips after it move earlier.
- The picture blend is the ffmpeg `xfade` filter (fade transition, linear); the sound crossfade is `acrossfade` with linear curves (half level at the middle). The pair is joined before the other segments are concatenated.
- Details and the rule for items placed by absolute time: [ADR-290](architecture-decisions.md#planned-for-330-adr-285-to-298).

## Rules
- The fade rules of [effects](architecture-effects.md#fade-inout) stay (length, both sides, out only, in only).
- A dissolve clip is re-encoded, never stream copied (as the fades are today).
- A project saved with a fade colour or a dissolve is format 17: 3.2.x and older refuse it.

## Tests (planned)
- Real ffmpeg: a fade in from white starts with white frames; a fade out into red ends with red frames; default black gives the 3.2.0 argv (golden).
- The middle of a 1 s dissolve is an even mix of the two frames (within 2 levels) and the sound is half of each source.
