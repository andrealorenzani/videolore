# Architecture: timer and vignette (planned, 4.1.0)

Part of [Architecture](architecture.md). Requirements: [Timer and vignette](business-timer-vignette.md) (REQ-406 to REQ-411). Decisions: ADR-311 to ADR-314 in [decisions](architecture-decisions.md#planned-in-410-adr-311-to-320).

## Overview
The **timer** is a text item with a time instead of a text: it uses the text pipeline (box, font, colour, shadow, lane, one ASS file for preview and export). The **vignette** is a clip effect drawn as two grey masks in the colour pipeline, after the clip's LUT. Neither needs a new renderer or a new crate.

## Components
| Part | Where | Role |
|---|---|---|
| Timer labels and events | `src/timer.rs` (pure) | `mm:ss` labels, one event per whole second, the zero fade tag, the 2 h limit |
| Timer item | `src/text.rs` (`TextItem.timer`) | mode, set time, fade switch; box and style from text |
| Vignette geometry and masks | `src/vignette.rs` (pure) | ellipse or circle radii, the softness band, the two 8-bit masks, PNG bytes |
| Vignette on a clip | `src/timeline.rs` (`Clip.vignette`) | dark, bright, softness, centre, radii, Keep circle |
| Render step | `src/render/steps.rs`, `graph.rs` | multiply by the dark mask, screen with the bright mask, after the LUT step |

## Main technical decisions
- **Timer is a text item kind (ADR-312).** Same box rules as text (drag, resize, lane, centred when added). Countdown or growing; minutes are not wrapped; one event per second; a countdown at zero stays at 00:00 or fades in one second (ASS `\t` alpha, no new renderer).
- **Timer length limit of 2 hours (TECHNICAL).** 7200 events per timer item, inside the existing 20000 text events per project. A longer timer is refused with a message.
- **Vignette is a clip effect, no keyframes (ADR-313).** Row after Apply LUT; drag, right-click or whole-video copy (one per clip, REQ-147); one undo step per change.
- **Vignette shape.** Distance r from the centre, measured in the radii (an ellipse; with Keep circle the radii are equal). The band is `smoothstep(1 - w, 1 + w, r)` with w = softness / 200. Dark edge multiplies by `1 - dark * s`; Bright centre is a screen with `bright * (1 - s)`. At 0 % and 0 % the picture is unchanged.
- **Masks, not a per-pixel expression.** The two masks are PNG files in the clip's private work folder, made once per parameter set and size (at most 16 kept). An expression in `geq` would run per pixel per frame on one thread (rejected, ADR-313).
- **Order.** Apply LUT, then Vignette, in the same RGB stage. In a 360 export the vignette is after the projection, as the LUT (ADR-314; decided by Andrea, Q-A4).

## Requirements at a glance
| REQ | Topic | Where |
|---|---|---|
| REQ-406 | Add Timer row and picture item | `text.rs`, popup |
| REQ-407 | Countdown or growing, mm:ss | `timer.rs` |
| REQ-408 | Font, colour, size, fade out at zero | `timer.rs`, ASS `\t` |
| REQ-409 | Vignette row and clip copies | `timeline.rs`, effect order |
| REQ-410 | Circle, handles, Keep circle | preview box, `vignette.rs` |
| REQ-411 | Dark edge, bright centre, softness | `vignette.rs`, render step |

## Non-functional targets (planned, ESTIMATE until measured)
- Timer: one event per second; a 2 h timer at most 7200 events; label and events within 1 ms per item.
- Vignette: mask generation at 1920x1080 measured by the PE; export of a clip with a vignette within 10 % of the same clip without one (not gated).
- Golden: projects without a timer or a vignette produce the same export commands as before.

## Security
- Timer text is digits only; no user text enters the ASS file.
- Masks are written only into the clip's private work folder (0700), named by a hash; the parameters are checked and clamped (0 to 100 %, radii finite and positive) on load, as the other effect values (REQ-029 format 18 rules).

## Tests
- Unit: label of 75 minutes (75:00), countdown 01:30 to 01:29, growing 00:05 at five seconds, zero fade tag only when the switch is on, 7200 s limit, Keep circle equal radii, softness 0 sharp step, 0/0 identity.
- Render: a vignette on clip 2 of 3 changes only that clip's graph; the same graph on preview and export.
- Tolerance: the formula against a test frame, 2 colour levels per channel (assumption, checked by a test).

## Dependencies
None added. Uses `image` (png, already enabled) for the mask PNG.

## Risks
- Timer minutes above 59 (MINOR, stated in the business).
- 2 h timer limit may be short for some users (Future work).
- Vignette on 360 spherical output: after the projection, fixed to the stored frame (Q-A4, decided by Andrea).
