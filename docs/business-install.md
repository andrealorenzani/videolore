# Business — Installation

Back to the [index](business.md).

## Features
- One double-click installer per operating system, with ffmpeg and everything else included; no terminal and no separate installs. It holds the editor, the player, the screen recorder and (4.0.1) the LUT generator, and the user chooses which to install; all are ticked by default (REQ-388 from 3.3.0; REQ-401).
  - **Windows (x86_64)**: a wizard with a component page; installs for the current user without administrator rights; a Start-menu entry per chosen program; uninstalled from Apps settings.
  - **macOS (Apple Silicon)**: a `.pkg` installer with a component page; installs the chosen apps into Applications after the administrator password prompt.
  - **Linux (x86_64)**: a graphical installer (an AppImage) with a choice page, run without a terminal; it adds the application-menu entries of the chosen programs.
- An application icon; `.vlproj` project files open in videolore with a double-click.
- An About / third-party notices screen listing every bundled component.
- One installer for each of the three systems is built automatically for every release and published on the release page. The executables of each program keep being published (REQ-389).

## Requirements
- REQ-030 (implemented): Import, preview and export work right after installation, with no ffmpeg installed on the machine. A message asking to install ffmpeg appears only if the bundled copy is missing or damaged. A user-chosen ffmpeg (Settings > Advanced, or an environment variable) can still override the bundled one. H.264 and HEVC export remain available.
- REQ-031 (implemented): An About / third-party notices screen (also shown by the installer) lists every bundled component and every speech model that can be downloaded (ffmpeg, the three speech models and others) with its version, licence and where to get its exact source code (a link or a written offer).
- REQ-040 (implemented): There is one double-click installer per operating system, needing no terminal and no separate installs (ffmpeg and runtimes included). Windows x86_64: wizard with a component page, per-user, no administrator rights, Start-menu entry, uninstall from Apps settings. macOS Apple Silicon: a `.pkg` installer with a component page, installing the chosen apps to Applications (REQ-388). Linux x86_64: a graphical installer (an AppImage) with a choice page, after a one-time documented permission step, run by double-click on current Ubuntu LTS and Fedora; it adds the application-menu entries and the `.vlproj` association of the chosen programs by itself. The Linux packages keep running on current Ubuntu LTS and Fedora even though they are built on a pinned build machine. Installers do no performance tuning: videolore sets itself up at its first start (REQ-045). Uninstalling never deletes user projects.
- REQ-041 (implemented): videolore has an application icon and `.vlproj` files are associated with it: double-clicking one opens it; the editor's association is made when the editor is chosen in the installer (REQ-388). If videolore is already running, on Windows and Linux the project opens in the running window (REQ-230); on macOS the file goes to the running application, and the unsaved-changes prompt (REQ-028) applies if the open project has unsaved changes.
- REQ-042 (implemented): One installer for each of the three operating systems is built automatically for every release and published on the release page (REQ-389), on explicitly pinned build machines. They are not code-signed; the README has one section per operating system with download and installation steps, including the first-launch steps (macOS Gatekeeper "unidentified developer", Windows SmartScreen "unknown publisher", Linux AppImage "allow executing as program"). Acceptance: every release has the three installers; the README covers those steps for each system.
- REQ-388 (implemented): Amends REQ-040 and REQ-341 (Andrea, 2026-11-28). **One installer with a choice.** Each operating system has one installer for the three programs: the editor, the player and the screen recorder. It asks which programs to install: one, two or all three; all three are ticked by default (MINOR). Each chosen program gets its own menu entry and its own file associations (`.vlproj` for the editor, the player's "Open with" entries as REQ-248); ffmpeg is installed once for all. Windows: a component page of the wizard, per user (REQ-040). macOS: a `.pkg` installer with a component page (one choice per program), unsigned, as all installers are (REQ-042); the apps install to /Applications after the usual administrator password prompt. Linux: a graphical installer with a choice page, run without a terminal (both decided by Andrea at REFINE, see Decided questions). Uninstalling removes the installed programs only; user projects and recordings are never deleted. Acceptance: installing only the player gives its menu entry and no editor or recorder file; installing all three gives three entries; uninstalling deletes no project or recording.
- REQ-389 (implemented): Amends REQ-042 and REQ-341. **The unique installer.** From 3.3.0 the separate installers of the three programs are no longer published: each release has one installer per operating system, built as REQ-042 and listed on the release page and in the README. The executables of each program keep being published: on Windows and macOS as a `.zip` of each program's folder with its own ffmpeg (for example `videolore-player-<version>-windows-x86_64.zip`), with no installer; on Linux as the AppImage and the `.tar.gz` of each program, as today (decided at REFINE, 2026-11-29). Acceptance: the release page lists the three installers and no installer of a single program; the README names them and gives their first-launch steps.
- REQ-402 (implemented): The ffmpeg bundled in the installers and the executables is a fixed, published release, not a daily build that the publisher may remove. When a pinned build is no longer published, the pin moves to a published build in a development of its own before the next release (decided by Andrea, 2026-12-02; the urgent case is the pinned daily build of 2026-11-27, expected to disappear around mid-December 2026). Acceptance: every installer of a release is built from a published, fixed ffmpeg release; the About screen lists that version (REQ-031).

## Key decisions
- ffmpeg is bundled (this reverses the 0.1.x rule that users had to install it), because the product must be easy to install for non-experts. The bundled build includes H.264 and HEVC encoders, which are GPL-licensed; their exact source code is published with every release, together with a written offer.
- Installers are unsigned; code signing and notarisation are not planned (Andrea, 2.0.2).
- Linux gets both an AppImage and a `.tar.gz`, because some systems handle one better than the other.
- Installer file names (Andrea, 2026-11-30): `videolore-setup-<version>-windows-x86_64.exe`, `videolore-setup-<version>-macos-aarch64.pkg` and `videolore-setup-<version>-linux-x86_64.AppImage`.
- On Windows, installation is per-user, so no administrator rights are needed.
- Computer detection is done by videolore itself at its first start, not by the installers, so the behaviour is the same on every system.
- The third-party notices note that patent licensing for H.264 and HEVC varies by country.

## Known limitations
- Unsigned installers: macOS and Windows show a warning on first launch, and the AppImage needs the "allow executing" permission once; the README explains each step.
- Some Linux file managers do not start a program from the extracted `.tar.gz` on double-click; the archive has a launcher and a desktop entry (REQ-231), and the README gives the fallback.
- Not yet verified on Windows, macOS or a real desktop (manual checks 55 to 57 in [Release verification](business-verification.md), pending; not a blocker).
- An old per-program install (3.2.0 or earlier) is not removed by the new installer; the user removes it by hand.
- Assumption: the way source code is offered for bundled components has not been reviewed by a lawyer (see the [roadmap](roadmap.md)).

## Decided questions (3.3.0)
- Q-IN1 (decided by Andrea): the form of the choice. macOS: (a) a `.pkg` installer with a component page, unsigned as the disk image is today. Linux: (a) a graphical installer with a choice page, run without a terminal. The other options (a disk image to drag from, a `.tar.gz` with launchers, an AppImage per program) are dropped.

## Out of scope
- Code signing and notarisation (not planned).
- Intel Macs, ARM Windows and ARM Linux; app stores; Linux distribution packages other than the AppImage and `.tar.gz`; automatic updates.
