# Architecture: reverse bullet time (3.3.0, planned)

Part of [Architecture](architecture.md). Requirements: [bullet time](business-bullet-time.md) (REQ-378 to REQ-382). Decisions: [ADR-285 to 289](architecture-decisions.md#planned-for-330-adr-285-to-298).

## Approach
- A 360 clip with one **reverse bullet time** effect. The effect is a time map and a camera turn; both are computed once and used by the preview and the export.
- **Time map (pure module `bullet`):** the clip's source is cut into five pieces in source order: normal speed, slowing ramp (the initial length of source footage before the frame), a hold on the frame (the rotation), speeding ramp (the final length after the frame), normal speed. A linear speed ramp from 100 % to 0 % takes twice its source footage on the timeline. The clip becomes longer by the initial length, the rotation duration and the final length.
- **Render:** each ramp is a `trim` and a `setpts` expression that is the inverse of the source distance; the hold is one frame made longer with `tpad`. The effect's sound is silence. The graph is the same for preview and export.
- **Camera turn:** during the hold the camera turns 360 degrees, yaw (Horizontal) or pitch (Vertical), in one direction. It is added to the clip's camera path; the flat view and the 360 export both show it (the 360 export writes the turn into the sphere, so it stays a 360 file).
- **Keys, subtitles and points of view** of the clip are mapped through the same time map; the effect does not move them.

## Limits and edits
- 360 clips only; one effect per clip; speed 100 %.
- Lengths: initial and final 0 to 10 s, rotation 0.5 to 30 s, steps of 0.1 s.
- A split or trim that would cut the footage of the effect is refused with a message; merge never joins such a clip; one undo restores the old settings.
- The file format is 17 (written by 3.3.0 and later only).

## Precision
- Cut boundaries and the effect's times are exact micro-second values (the `time` module). Floats are used only for the speed ramps (the expressions) and for mapping keys, so a key can be off by less than one millisecond.

## Performance and risks
- The turn is one camera command per output frame during the hold; a 360 export of a long turn costs more than a still camera (measured in the 3.3.0 verification).
- A 0.5 s turn at 30 frames per second moves 24 degrees per frame; the ends are exact, the steps in between are not smooth (stated in the release notes).
- The vertical turn passes over the top: the pitch values are wrapped to -180 to 180 degrees, the range of the `v360` filter on the pinned ffmpeg build (checked by the test).

## Tests (planned)
- Unit: the time map, footage checks, turn values; the timeline's lengths, refusals and undo.
- Real ffmpeg: the preview and the export show the same frame at three sample times; the 360 export keeps its marker and shows the turn at a quarter (yaw 90 degrees).
