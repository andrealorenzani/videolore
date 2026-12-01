# Business — Cross dissolve and fade colour (3.3.0)

Back to the [index](business.md). Two extensions of the fades: a boundary between two clips can be a cross dissolve instead of a fade through black, and every Fade IN/OUT can start or end in a chosen colour. The fade rules of [Effects and frame options](business-effects-frame.md) (length, both, out only, in only) stay.

## Features (3.3.0)
- **Transition at a boundary**: the boundary's fade is **Fade through colour** (the fade through black of today, the default) or **Cross dissolve**.
- **Cross dissolve**: the picture blends from the outgoing clip to the incoming clip, and the sound crossfades.
- **Fade colour**: a Fade IN starts from a chosen colour and a Fade OUT ends in a chosen colour (for example fade from white, or fade into red). The default is black.

## Requirements
- REQ-383 (implemented): Amends REQ-011, REQ-274 and REQ-275. At a boundary between two clips with a fade on both sides (REQ-275 **both**), the boundary's popup has a **Type** choice: **Fade through colour** (the default, the REQ-011 fade-out and fade-in) or **Cross dissolve**. A cross dissolve lasts the fade length of REQ-274: the two clips overlap by that length, and the picture is a mix of the two that moves from the first to the second, and the sound is a crossfade (the outgoing sound goes down as the incoming one goes up, in a straight line, MINOR). The timeline gets shorter by that length: the later clips move earlier by it, and every clip keeps all its footage (Andrea, Q-XD1 option a). One undo restores the old type. Acceptance: at the middle of a 1 s cross dissolve the picture is an even mix of the two frames (within 2 colour levels); the sound at the middle is the two sources at half level; the timeline is shorter by the dissolve length and no footage is cut; the choice is stored in the project; one undo restores the fade through colour.
- REQ-384 (implemented): Amends REQ-275. The cross dissolve is only possible where two adjacent clips meet at a boundary with a fade on both sides. Where the boundary has an out-only or in-only fade, the Type choice is greyed out with the reason "Cross dissolve needs two adjacent clips with a fade on both sides". A gap between two clips cannot occur, because the video track has no gaps (accepted deviation, Andrea 2026-11-30). The first clip's start and the last clip's end keep the Fade IN/OUT of REQ-083. Acceptance: a boundary with an out-only or in-only fade shows the choice greyed with the reason; a boundary with both fades allows the choice; a cross dissolve between clip 1 and clip 2 shortens the timeline by its length and moves the later clips earlier by it.
- REQ-385 (implemented): Amends REQ-107, REQ-274, REQ-083 and REQ-275. Every Fade IN/OUT has a **Colour** choice in its popup: the colour a Fade IN starts from and the colour a Fade OUT ends in; a boundary with both fades has one colour for each side. The default is black, so existing projects look the same. The colour fades the picture only; the sound fades as before (MINOR). A whole-video Fade IN/OUT copies the colour to its first clip's start and last clip's end (REQ-083). Stored in the project; older versions refuse the file (REQ-029). Acceptance: a fade in from white: the first frames of the clip are white and the picture comes in from it (preview and export); a fade out into red: the last frames are red; default black gives the same output as 3.2.0; one undo restores the old colour.

## Key decisions (3.3.0)
- [MINOR] The cross dissolve has the length of the fade (REQ-274): one length in one popup, no second setting.
- Andrea (Q-XD1 option a): the cross dissolve overlaps the two clips by its length; the timeline shortens by that length; all footage is kept.
- [MINOR] Fade colour is the colour control the editor already uses for text colours (any colour, with black as the default); no fixed list of colours.
- [MINOR] Fade colour applies to the fades of the picture only; the sound fade stays the volume fade.
- Accepted deviation (Andrea, 2026-11-30): a gap between clips cannot occur, so the greyed reason of REQ-384 shows only at out-only and in-only boundaries.

## Known limitations
- Checked by eye only so far (manual checks 52 and 53, pending; not a blocker).

## Out of scope
- Other transitions (wipes, slides, custom curves); a dissolve with a gap between clips; keyframes for the fade colour; a fade colour on the audio.
