# Architecture: the unique installer (3.3.0)

Part of [Architecture](architecture.md). Requirements: [installation](business-install.md) (REQ-388, REQ-389; REQ-040 and REQ-042 amended). Current installers and the release pipeline: [packaging](architecture-packaging.md). Decisions: [ADR-294 to 298](architecture-decisions.md#built-in-330-adr-285-to-298).

## What a release holds (3.3.0)
| System | Installer (one for the three programs) | Per-program downloads |
|---|---|---|
| Windows x86_64 | `videolore-setup-<ver>-windows-x86_64.exe` (NSIS wizard, component page) | `…-windows-x86_64.zip` of each program's folder |
| macOS Apple Silicon | `videolore-setup-<ver>-macos-aarch64.pkg` (component page, unsigned) | `…-macos-aarch64.zip` of each program's `.app` |
| Linux x86_64 | `videolore-setup-<ver>-linux-x86_64.AppImage` (graphical installer, choice page) | the existing AppImage and `.tar.gz` of each program |

The three separate installers of 3.2.x are no longer published. The unique installer lists the programs as choices (editor, player, screen recorder), all ticked by default. Planned 4.0.1: a fourth choice, the LUT generator (ADR-308, REQ-401), ticked by default too.

## Layout of a staged install
- One folder per program (the executable, its notices, fonts and icon; no ffmpeg) and one shared `ffmpeg` folder (the pinned build of `packaging/ffmpeg.lock`).
- The programs look for ffmpeg in this order: the app setting, the environment variable, their own folder (the per-program downloads carry their own copy), the shared folder, then `PATH`.
- Shared folder: Windows `%LOCALAPPDATA%\Programs\videolore\ffmpeg`; Linux `~/.local/share/videolore/ffmpeg`; macOS `/Library/Application Support/videolore/ffmpeg`.

## Per system
- **Windows:** NSIS script `packaging/windows-installer.nsi` (NSIS pinned in `packaging/tools.lock`). Per user, no administrator rights. One section per program and the shared ffmpeg; a program's Start-menu entry and file associations (`.vlproj` for the editor, the player's "Open with" entries) only when its section is chosen. Uninstall from Apps settings removes the installed programs only.
- **macOS:** one package per app and one for the shared ffmpeg, joined by a distribution file with a choice per program (all selected). Installs in the system domain (`/Applications`): the usual administrator password prompt. Unsigned as the disk image is today: the first launch needs the right-click "Open" step in the README.
- **Linux:** the installer is a Rust program in the `installer/` folder of the workspace, with the same windowing library as the programs, packaged as an AppImage. Pages: choice, progress, done. Its payload is a folder inside the AppImage; it copies the chosen programs to `~/.local/share/videolore/<program>`, writes their desktop entries, icons and the `.vlproj` type itself, and keeps an install record. Run again, it offers Repair or Uninstall. Like the programs' AppImages, it needs the one-time "allow executing" step.

## Safety
- No network. The payload has a SHA-256 manifest, checked before the first copy. Paths must be relative and stay inside the target folder. A folder that videolore did not create is never overwritten.
- Uninstall removes only the files of the install record. Projects and recordings are never touched.
- Installers are unsigned (decided before).

## Performance and size
- Copying runs in a worker thread; the window answers within 200 ms per frame while it copies.
- Size: estimate 100 to 160 MB for the Linux installer (measured in CI); the three programs with their own ffmpeg were 70 to 130 MB each.

## Tests
- Unit (the `installer` crate): manifest check, safe paths, choice to file list, install record, desktop entry text.
- CLI silent install and uninstall into a temporary folder (test in the crate); CI: silent NSIS install of all sections, `pkgutil --expand` on the pkg, `installer-config.yml` checks of the names and sections.
- The lookup order of ffmpeg has a unit test per step.
