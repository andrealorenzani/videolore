# Business — LUT generator (4.0.1)

Back to the [index](business.md).

**videolore-lut-generator** is a desktop program that creates a LUT file (a table that changes the colours of a picture) from an image. The user does not need to be an expert: the program has the usual colour tools of an image editor, and the user sees the picture change while adjusting. The LUT made here is used in the editor through [Apply LUT](business-lut.md). It is a program of this repository: it is shipped in the same installer as the editor, the player and the screen recorder, and shares their version, CI and releases (decided by Andrea, 2026-12-02).

## Users
- **Video makers without colour training** who want a look for their clips, and who prefer sliders to curves and levels.
- **Users who have a before and after picture** (a graded photo and the original) and want the LUT that turns one into the other.

## Features
- **Main section**: the picture, shown at first start with the sample `assets/images/lut-generator-sample.png`; **Import image…** in the menu opens another picture.
- **Tune image** (right side): brightness, contrast, saturation, ambience, highlights and shadows.
- **Colour** (right side): for the basic colours red, green, blue, cyan, magenta, yellow, purple, white and black: hue, saturation and luminance.
- **Live picture**: the picture updates at each change; every change is kept at full colour precision, so the LUT is built from the settings, not from the preview.
- **Two images**: an original and a modified picture of the same size; the program works out the colour change between them and builds the LUT from it.
- **Export LUT**: a 3D LUT as `.cube` (default), `.3dl` or `.csp`, with 17, 33 or 65 points per edge (default 33).

## Requirements
- REQ-393 (implemented): The program videolore-lut-generator opens a main section with the picture (at first the sample `assets/images/lut-generator-sample.png`); the menu's Import image… replaces it; the colour tools are on the right. Acceptance: the sample is shown at first start; Import image… shows the chosen picture in its place.
- REQ-394 (implemented): Tune image: Brightness, Contrast, Saturation and Ambience (vibrance: raises the less saturated colours more and protects skin tones and strong colours), Highlights (raises the light tones towards white; dark tones stay dark), Shadows (lifts the dark tones; light tones stay light). Each is a slider from -100 to +100, default 0, with Reset. Acceptance: at 0 the picture is unchanged; Highlights +100 brightens near-white areas and leaves black unchanged; Shadows +100 lifts near-black areas and leaves white unchanged.
- REQ-395 (implemented): Colour: for red, green, blue, cyan, magenta, yellow, purple, white and black, Hue, Saturation and Luminance sliders (-100 to +100, default 0). A change touches the pixels close to that colour and fades into its neighbours; white and black change the light and dark tones. Acceptance: Saturation -100 on red makes the red areas grey and leaves blue and green as they were; Reset gives back the picture.
- REQ-396 (implemented): Every tool change updates the picture at once and is one undo step; the program keeps the adjustments at full colour precision (at least 16 bits per channel, assumption), so the LUT is built from the adjustments, not from the preview. Acceptance: undo restores the previous setting; the LUT of the same settings is the same on every run.
- REQ-397 (implemented): Two images: the user chooses an original and a modified image. Both must have the same width and height; otherwise the program refuses with a message that gives both sizes and changes nothing. The program builds the LUT from the colour pairs of the two pictures; the Tune image and Colour tools can be applied on top (assumption). Acceptance: a modified picture made by +20 brightness gives a LUT whose result on the original is within 2 colour levels per channel of the modified picture for the colours of the pair.
- REQ-398 (implemented): Export LUT: a 3D LUT in `.cube` (default), `.3dl` or `.csp`, with 17, 33 or 65 points per edge (default 33). The file is written only when the export succeeds; an existing file is replaced only after a confirmation. Acceptance: a `.cube` written here is accepted by Apply LUT in the editor (REQ-135, REQ-300) and gives the same colours as the preview.
- REQ-399 (implemented): The pictures that can be opened are PNG and JPEG (assumption). A picture that cannot be read is refused with a message that names the file; nothing changes.
- REQ-400 (implemented): Quality: on the sample picture, the exported LUT reproduces the preview within 2 colour levels per channel at 65 points and within 4 at 33 points (assumption, checked by a test).
- REQ-401 (implemented): The program runs on Windows, macOS and Linux and is in English only, like the other programs (assumption). It is one of the programs of the installer, ticked by default like the others (MINOR), and it shares the version and the releases of this repository (Andrea, 2026-12-02).

## Key decisions
- The program is a separate program (the user's wording), not an editor effect: the editor keeps only Apply LUT and the colour tools are not added to its Effects list. Delivery (Andrea, 2026-12-02): a program of this repository, in the same installer, with the same version, CI and releases; no own repository and no own installer.
- Ambience is read as vibrance; the Colour list adds yellow, which the user's list lacked; purple is kept (assumption, MINOR).
- Default LUT size 33 points: a common size that balances file size and accuracy (assumption).
- The LUT formats are the ones the editor reads (REQ-300); 3D only in this version.

## Round trip with the editor (4.1.0)
Decided by Andrea for 4.1.0: videolore and the generator work together. The editor sends the current frame to the generator, and the generator sends the LUT it built back to the editor. Both must be available: installed, or already open (the same installer holds both).
- REQ-403 (implemented): The editor's Apply LUT popup has **Send frame to LUT generator**: it sends the picture at the playhead as shown in the preview, except the clip's own Apply LUT, which is left out (MINOR; Andrea, 2026-12-08). If the generator is open, the picture becomes its main picture (REQ-393); if it is not open but installed, it is started with the picture. The editor's project does not change. Acceptance: at a playhead on a clip with Apply LUT and another effect, the generator shows that effect and not the clip's LUT; the project file is unchanged; with the generator neither open nor installed, a message names it and nothing else happens.
- REQ-404 (implemented): The generator's **Send LUT to videolore** sends the LUT built from the current settings, at the size set by the Size selector next to the button (17, 33 or 65 points; REQ-398; MINOR), to the editor. The editor sets it as the Apply LUT of the clip the frame came from, replacing that clip's LUT, as one undo step (MINOR). If that clip is no longer in the project, the editor shows a message and changes nothing. If the frame has no clip context (the generator's picture was imported from a file), the open editor keeps the LUT in the Apply LUT favourites (REQ-294) with a status line and changes no clip (Andrea, 2026-12-08). Acceptance: after Send LUT, the clip's Apply LUT shows the generator's file and its preview matches the generator's preview within 2 colour levels per channel (assumption); one undo restores the old LUT; from a picture imported from a file, the LUT is listed in the favourites with a status line and no clip changes.
- REQ-405 (implemented): A send works only when the other program is open or installed; when neither is, the sender shows a message that names the program, and nothing changes. When the editor is installed but not open, the generator's Send LUT to videolore starts the editor, which opens a new unsaved project whose Apply LUT favourites (REQ-294) hold the received LUT; the user then applies it to a clip from the clip's Apply LUT (MINOR: a project has no place to hold an unused LUT). A received LUT with no clip context (the picture was imported from a file) is also kept in the Apply LUT favourites (REQ-294) with a status line, as REQ-404 says (MINOR). Acceptance: with the editor installed and closed, Send LUT opens the editor with that project; the LUT is not applied to any clip until the user does so; with the editor neither open nor installed, a message names it and nothing else happens. The data passes between the two programs on this computer only, never over a network (the offline rule of the [index](business.md)).

## Out of scope
- LUT output as an image (HALD) and 1D LUTs; colour management and ICC profiles; curves, levels and masks; RAW input; batch processing of many pictures; editing an existing LUT file.

## Known limitations
- The LUT of a before and after pair is defined by the colours of the pair; colours that are not in the pair are estimated, so the result may differ from what the user expects there.
- A LUT made for one picture is a general colour change, not a fix for every picture.
- Quality (REQ-400) is demonstrated for a moderate look only: on the sample, 1.79 levels at 65 points and 3.26 at 33 points. Strong settings and clipped colours were not measured and may differ by more than 2 levels (65 points) or 4 levels (33 points).
- Export to `.3dl` is refused for a very dark table (reason as given by the implementation; not measured further).

## Decisions (4.0.1, Andrea, 2026-12-02)
- Delivery: a program inside this repository like the player and the screen recorder, in the same installer, sharing version, CI and releases.
- Scope of 4.0.1: the urgent ffmpeg pin fix (REQ-402), the project page (REQ-390 to REQ-392) and this program (REQ-393 to REQ-401) all go into 4.0.1.
