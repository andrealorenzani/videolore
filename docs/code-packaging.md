# Code — installers, notices and known limitations

## Release assets

Since 3.3.0 (REQ-388, REQ-389) a release has twenty files (REQ-401): one installer of the four programs per system, each program on
its own, and the third-party sources. `packaging::release_assets` lists them; a test checks the names against
`scripts/package.sh` and the workflow. `<name>` is `videolore`, `videolore-player`, `videolore-screen-spy` or
`videolore-lut-generator`. The LUT generator runs no ffmpeg: none of its own downloads holds one.

| File | Made by (`scripts/package.sh <target> ...`) |
|---|---|
| `videolore-setup-<ver>-windows-x86_64.exe` | `setup`: NSIS 3.09 (`packaging/windows-installer.nsi`), per user in `%LOCALAPPDATA%\Programs\videolore`, component page (all selected), Start-menu entries, `.vlproj` association, "Open with" entries of the player, uninstall from Apps settings |
| `videolore-setup-<ver>-macos-aarch64.pkg` | `setup`: `pkgbuild` per app and for ffmpeg, `productbuild` with `packaging/macos/distribution.xml` (one choice per program); system install, administrator password |
| `videolore-setup-<ver>-linux-x86_64.AppImage` | `setup`: the installer of `installer/` with `payload/` and its `manifest.sha256` |
| `<name>-<ver>-windows-x86_64.zip` | the program's folder with its own ffmpeg and DLLs |
| `<name>-<ver>-macos-aarch64.zip` | the `.app` made by cargo-packager 0.11.8 (ffmpeg inside), ad-hoc `codesign`, `ditto` |
| `<name>-<ver>-linux-x86_64.AppImage` | hand-built AppDir + appimagetool 1.9.1 with the pinned static type2 runtime (needs `fusermount3`, not libfuse2) |
| `<name>-<ver>-linux-x86_64.tar.gz` | folder with the program (0755), `ffmpeg`, `ffprobe`, notices, icon, launcher, desktop entry, `README.txt` (the editor's has the marker `.videolore-bundle`) |
| `videolore-<ver>-third-party-source.tar.xz` | `sources`: FFmpeg sources of the bundled builds, the build scripts at the pinned commits, font reference and licence, README |

Nothing is code-signed (Gatekeeper / SmartScreen show a warning the first time).

### Order of the packaging
The programs come first: each also stages `dist/payload-<target>/` (Linux and Windows: `<name>/` with executable, notices,
fonts, icon; macOS: `<display name>.app` without ffmpeg). `setup` then adds `payload/ffmpeg` and builds the installer.
On Windows `package.sh` writes one NSIS include to copy and one to delete the files of each payload folder, so that
uninstalling removes exactly what was installed (no recursive removal).

### The installers' ffmpeg
Lookup order (`ffmpeg::locate`): setting, `VIDEOLORE_FFMPEG`, the program's own folder (and the macOS `Resources`), the
shared folder of the installer (`ffmpeg::shared_dir`: `%LOCALAPPDATA%\Programs\videolore\ffmpeg`,
`~/.local/share/videolore/ffmpeg`, `/Library/Application Support/videolore/ffmpeg`), `PATH`.

### The Linux installer (`installer/`, crate `videolore-setup`)
`videolore-setup [--payload DIR] [--target DIR] [--install all|editor,player,screen-spy,lut-generator | --uninstall]`; without an action
a window (choose, progress, done; Uninstall when something is installed). It checks every file against the manifest
before the first copy, accepts relative plain paths only, never overwrites a folder that is not empty and lacks its
marker `.videolore-setup`, records what it wrote in `videolore/install.json` and removes only that. The marker differs
from `.videolore-bundle` so that the installed editor does not rewrite the menu entry at start-up.

### cargo-packager configuration (macOS)

`scripts/package.sh macos-aarch64 [product]` writes `dist/stage-.../Packager.toml` and runs
`cargo packager --release --config` on it. Rules (cargo-packager 0.11.8 rejects unknown keys and wrong enum spellings):
every path is absolute; `name` must be present; enum values are camelCase (`role = "editor"`).

`--config-only` (`macos-aarch64 <product>|setup`, `windows-x86_64 setup`) writes only the configuration files; a unit test
(`packager_config_is_valid_for_cargo_packager`) checks them. `linux-x86_64 <product>|setup --stub` builds the AppImages
from stub programs with the pinned appimagetool in `dist/stub/`. The CI job `package-config` runs both on every push and
pull request.

## Bundled ffmpeg

- Pinned in `packaging/ffmpeg.lock` (URL + SHA-256 per platform, version, licence, build-script
  commit, source): BtbN `linux64-gpl` (static) and `win64-gpl-shared`, Martin Riedl's macOS arm64
  release build. Refresh the pins on every release; a vanished URL makes CI fail loudly (when
  the CI cache of the old copy is gone).
- BtbN's repository is now `FFmpeg-Builds/FFmpeg-Builds`. Its daily builds are removed after
  about two weeks; the last build of each month is kept, so a BtbN pin is always a month-end
  build (`tests/ffmpeg_pin.rs`, REQ-402). 4.0.1 pins the build of 2026-11-30 (9.1-7-gb19b76de55)
  on Linux and Windows and Martin Riedl's 9.1 on macOS. Check a new pin against the release's
  `checksums.sha256`, and update `CONTRIBUTING.md` and the `Version:` line of
  `packaging/notices/third-party*.txt`.
- `scripts/fetch-ffmpeg.sh <target> <dir>` downloads, checks the SHA-256 and extracts only
  `ffmpeg`, `ffprobe` (and the DLLs on Windows).
- Every download (these scripts and the speech files in `build.yml`) uses
  `curl --retry 3 --retry-delay 5 --retry-all-errors -o <file>`: any failed request is tried
  again, curl empties the file first, and the SHA-256 check follows.
- `scripts/package.sh` refuses a copy without the encoders libx264, libx265, libvpx-vp9, libopus,
  the video hardware encoders of its system (Linux: `h264/hevc_nvenc`, `_qsv`, `_vaapi`; Windows:
  `_nvenc`, `_qsv`, `_amf`; macOS: `_videotoolbox`) and the filters subtitles, amix, alimiter,
  psnr; the Linux copy must be dynamically linked (the hardware libraries libva, libcuda and
  libvpl are loaded from the system at run time).
- Location: next to the executable (Windows install folder, `Contents/MacOS` on macOS,
  `usr/bin` in the AppImage, the tar.gz folder).

### videolore screen spy (3.1.2)
`scripts/package.sh <target> screen-spy`: identifier `io.github.andrealorenzani.videolore-screen-spy`, no file association, the
no subtitle fonts, `packaging/linux/screen-spy.desktop` in the AppImage, the macOS minimum 11.0 like the
others (older Macs open it and read why they cannot record) with `packaging/macos/screen-spy-info.plist` (microphone and
system-audio usage texts, `info-plist-path`), notices `third-party-screen-spy.txt` and `rust-crates-screen-spy.txt`. The smoke
test also requires the system's capture devices (`x11grab` and `pulse`, `gdigrab`, `avfoundation`) and `aac`, `pcm_s16le`.

## Notices

- `packaging/notices/third-party.txt`: components, licences, sources, written offer, H.264/HEVC
  patent note (shown in the About screen; the Windows installer shows those of the three programs).
- `packaging/notices/third-party-player.txt`, `third-party-screen-spy.txt`: the same for the other two programs.
- `packaging/notices/rust-crates*.txt` (four, one per program and the Linux installer): generated by `scripts/notices.sh` (cargo-about with
  `about.toml` / `about.hbs`); regenerate after any dependency change, CI checks it.
- `deny.toml`: licence allow-list, advisories, sources (cargo-deny).
- `assets/fonts/`: Noto Sans Bold 2.015 with `OFL.txt` and `SOURCE.txt` (URL and SHA-256).
- `assets/icon/videolore.svg`: the icon; `scripts/icons.sh` regenerates `icon.png`,
  `icon-256.png`, `icon.ico`, `icon.icns` and `icon-256.rgba` (the window icon, embedded).

## Desktop integration

- **Windows / macOS:** the installer registers `.vlproj`. A double-clicked project is passed as
  the first argument (Windows) or as an Apple Event (macOS, handled by `desktop::macos`).
- **Linux:** at start-up the AppImage (`$APPIMAGE`) or the tar.gz copy (marker file) writes
  `~/.local/share/applications/videolore.desktop`, the 256 px icon and the `*.vlproj` MIME type,
  and refreshes them when the file was moved; source builds do nothing. "Remove from application
  menu" in the About screen deletes them.
- Since 2.0.4 a project double-clicked while videolore runs opens in the running window on Windows
  and Linux too (`instance`: lock file, heartbeat and inbox in `<cache>/instance`), after the
  unsaved-changes prompt; with no reachable window a new one opens as before. On macOS it reaches
  the running window by itself. The Linux tar.gz has `videolore.sh` (a launcher) and
  `videolore.desktop` (an entry that starts the launcher from its own folder, `%k`) for file
  managers that do not start an extracted program on double-click.
- macOS: the menu bar has Hide, Hide Others, Show All, Minimize and Zoom (`desktop::macos_menu`,
  built with `objc2-app-kit` when the application is about to finish launching); Cmd+Q is not
  a menu key: it reaches the program and its unsaved-changes prompt.
- CI and packaging checks of 2.0.4: `installer-config.yml` (also on pull requests that touch the
  packaging; the executables and installers wait for it), `advisories.yml` (weekly `cargo deny
  check advisories`), the named `cpu_message` test step, `packaging/tools.lock` `[nsis]` (the
  Windows installer checks the NSIS zip's SHA-256 first, `7z` extracts it and its `makensis` is used) and the Windows licence file written
  with a UTF-8 byte-order mark.

## Manual checklist per OS (before publishing a release)

Things CI cannot check. For each of Windows 11, macOS (Apple Silicon), Ubuntu LTS and Fedora:

1. Download the installer from the release page; install it by double-click (Windows wizard
   without admin rights; macOS package: right-click, Open, administrator password; on Linux mark
   the AppImage executable). Choose only one program once and check that only it appears; also
   try one program's own download.
2. First launch: confirm the SmartScreen ("More info → Run anyway") or Gatekeeper ("Open
   Anyway" in Privacy & Security) step works as the README describes; the window opens in about
   a second and "checking ffmpeg…" disappears without an ffmpeg installed on the machine.
3. Import a video, play it, export it (H.264 and, with an HEVC source, HEVC that plays in
   QuickTime/Photos). With Export = Faster, run the QG-05 checklist of
   [code-hardware-qg05.md](code-hardware-qg05.md) on the machines that have the hardware.
4. Generate subtitles: the consent dialog appears, the download works, subtitles are shown in
   the preview and burned into the export.
5. Save a project, close and double-click the `.vlproj`: videolore opens it. With videolore
   already running: a second window on Windows/Linux; on macOS the same window, with the
   unsaved-changes question when needed.
6. The menu entry / Start-menu entry has the icon (Linux: after the first start).
7. Close the window and quit with Cmd/Ctrl+Q with unsaved changes: the question appears.
8. Uninstall (Windows Apps settings; delete the apps on macOS; run the Linux installer again and
   choose Uninstall): the projects and recordings are still there.

## Known limitations

- Installers are not code-signed: a one-time confirmation is needed on first launch.
- Subtitle text in scripts other than Latin, Greek and Cyrillic falls back to the system fonts in
  the export (it can differ per OS or show boxes) and may not be readable in the app's editor.
- Removing a file from the media list also drops the undo history when an undo step refers to it.
- On macOS the standard application menu (Hide, Minimize) is switched off so that Cmd+Q can ask
  about unsaved changes.
- The proxy cache is never cleaned automatically; "Clear preview copies" empties it.
- Subtitle generation on x86-64 needs a CPU with AVX2, FMA and F16C (2013 or newer); on an older
  processor "Generate subtitles" shows a message instead (lines can still be added by hand). There
  is no slower fallback engine (not planned).
- Hardware video encoding ("Export: Faster") depends on the graphics driver; see the known
  limitations in [code-hardware.md](code-hardware.md).
- Speech is transcribed in 120-second chunks; a word cut at a chunk boundary can be lost.
- Some Linux file managers do not start a program from the tar.gz folder on double-click (see
  its `README.txt`).
- While an export and playback run together, other ffmpeg work (analysis, proxies) waits.
