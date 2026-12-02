#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Andrea Lorenzani
#
# Builds the downloads of one program (the editor by default, videolore player or videolore
# screen spy, videolore LUT generator) or the one installer of the four (setup) for one target, from already built
# release executables (cargo build --release --locked --workspace) and the pinned ffmpeg
# (scripts/fetch-ffmpeg.sh). The programs come first: each also stages its folder in
# dist/payload-<target>/, which `setup` then packs with the shared ffmpeg.
#   scripts/package.sh linux-x86_64 [editor|player|screen-spy|lut-generator]
#                                  -> <name>-${VERSION}-linux-x86_64.AppImage and .tar.gz
#   scripts/package.sh windows-x86_64|macos-aarch64 [editor|player|screen-spy|lut-generator]
#                                  -> <name>-${VERSION}-<target>.zip (own ffmpeg, no installer;
#                                     the LUT generator uses no ffmpeg and carries none)
#   scripts/package.sh linux-x86_64 setup    -> videolore-setup-${VERSION}-linux-x86_64.AppImage
#   scripts/package.sh windows-x86_64 setup  -> videolore-setup-${VERSION}-windows-x86_64.exe
#   scripts/package.sh macos-aarch64 setup   -> videolore-setup-${VERSION}-macos-aarch64.pkg
#   scripts/package.sh sources     -> videolore-${VERSION}-third-party-source.tar.xz
#   scripts/package.sh macos-aarch64 [editor|player|screen-spy|lut-generator|setup] --config-only
#   scripts/package.sh windows-x86_64 setup --config-only
#                                  -> only the configuration files in dist/stage-*/
#   scripts/package.sh linux-x86_64 [product] --stub
#                                  -> packages of stub programs in dist/stub/ (CI check)
#   scripts/package.sh tool NAME   -> downloads the pinned tool NAME of packaging/tools.lock
#                                     and checks its SHA-256 (VIDEOLORE_TOOLS_LOCK names
#                                     another lock file)
# <name> is videolore (editor), videolore-player, videolore-screen-spy or
# videolore-lut-generator. Output goes to
# dist/. Tools: cargo-packager (macOS apps; version in packaging/tools.lock), appimagetool +
# type2 runtime (Linux, pinned by SHA-256), NSIS (Windows installer, pinned by SHA-256),
# pkgbuild and productbuild (macOS installer), 7z, curl, git.
set -euo pipefail
cd "$(dirname "$0")/.."
target="${1:?usage: package.sh linux-x86_64|windows-x86_64|macos-aarch64|sources|tool [editor|player|screen-spy|lut-generator|setup] [--config-only]}"
shift
toolslock="${VIDEOLORE_TOOLS_LOCK:-packaging/tools.lock}"
product=editor
config_only=0
stub=0
for a in "$@"; do
    case "$a" in
    editor | player | screen-spy | lut-generator | setup) product="$a" ;;
    --config-only) config_only=1 ;;
    --stub) stub=1 ;;
    *) if [[ "$target" == tool ]]; then product="$a"; else echo "unknown argument $a" >&2; exit 2; fi ;;
    esac
done
VERSION=$(scripts/version.sh get)
dist=dist
# stub packages are only a check of the packaging: never mixed with real output
[[ $stub -eq 0 ]] || dist=dist/stub
# One product, one set of names (the packages differ mainly by these).
if [[ "$product" == setup ]]; then
    pname=videolore-setup
    pdisplay="videolore setup"
    pident=io.github.andrealorenzani.videolore-setup
    pdesc="The installer of videolore, its player, screen recorder and LUT generator"
    pcrates=rust-crates-setup.txt
    pthird=third-party.txt
    stage="$dist/stage-$target-setup"
elif [[ "$product" == player ]]; then
    pname=videolore-player
    pdisplay="videolore player"
    pident=io.github.andrealorenzani.videolore-player
    pdesc="Simple video player with a 360 view and subtitles"
    pcrates=rust-crates-player.txt
    pthird=third-party-player.txt
    stage="$dist/stage-$target-player"
elif [[ "$product" == screen-spy ]]; then
    pname=videolore-screen-spy
    pdisplay="videolore screen spy"
    pident=io.github.andrealorenzani.videolore-screen-spy
    pdesc="Records the screen with the computer sound and the microphone"
    pcrates=rust-crates-screen-spy.txt
    pthird=third-party-screen-spy.txt
    stage="$dist/stage-$target-screen-spy"
elif [[ "$product" == lut-generator ]]; then
    pname=videolore-lut-generator
    pdisplay="videolore LUT generator"
    pident=io.github.andrealorenzani.videolore-lut-generator
    pdesc="Creates a LUT file from a picture with simple colour tools"
    pcrates=rust-crates-lut-generator.txt
    pthird=third-party-lut-generator.txt
    stage="$dist/stage-$target-lut-generator"
else
    pname=videolore
    pdisplay=videolore
    pident=io.github.andrealorenzani.videolore
    pdesc="Non-destructive video editor for short social videos"
    pcrates=rust-crates.txt
    pthird=third-party.txt
    stage="$dist/stage-$target"
fi
ffdir="$dist/ffmpeg-$target"
payload="$dist/payload-$target"
mkdir -p "$dist"

# Value of KEY in section [SECTION] of a lock file: lockval FILE SECTION KEY
lockval() {
    awk -v sec="[$2]" -v key="$3" '
        /^[[:space:]]*#/ { next }
        /^\[/ { insec = ($0 == sec); next }
        insec { split($0, kv, "="); k = kv[1]; gsub(/[[:space:]]/, "", k)
                if (k == key) { v = substr($0, index($0, "=") + 1); gsub(/^[[:space:]]+|[[:space:]]+$/, "", v); print v; exit } }
    ' "$1"
}

sha256() {
    if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# fetch_tool NAME FILE: downloads a pinned tool from packaging/tools.lock and checks it.
# --retry-all-errors (every curl here): also retries statuses curl does not call transient;
# with -o, curl empties the file before a new attempt.
fetch_tool() {
    local url sha
    url=$(lockval "$toolslock" "$1" url)
    sha=$(lockval "$toolslock" "$1" sha256)
    [[ -n "$url" && -n "$sha" ]] || { echo "no pinned tool $1 in $toolslock" >&2; exit 1; }
    curl -fsSL --retry 3 --retry-delay 5 --retry-all-errors -o "$2" "$url"
    [[ "$(sha256 "$2")" == "$sha" ]] || { echo "checksum mismatch for $1" >&2; exit 1; }
}

# package.sh tool NAME: the pinned tool is downloaded and checked, nothing else (CI, tests).
if [[ "$target" == tool ]]; then
    name="${product}"
    [[ "$name" != editor ]] || { echo "usage: package.sh tool NAME" >&2; exit 2; }
    tmp=$(mktemp)
    trap 'rm -f "$tmp"' EXIT
    fetch_tool "$name" "$tmp"
    echo "$name is the pinned file"
    exit 0
fi

# Video hardware encoders ("Export: Faster") each bundled ffmpeg must have.
hw_encoders() {
    case "$1" in
    linux-x86_64) echo h264_nvenc hevc_nvenc h264_qsv hevc_qsv h264_vaapi hevc_vaapi ;;
    windows-x86_64) echo h264_nvenc hevc_nvenc h264_qsv hevc_qsv h264_amf hevc_amf ;;
    macos-aarch64) echo h264_videotoolbox hevc_videotoolbox ;;
    esac
}

# What the screen recorder captures with on each system.
capture_devices() {
    case "$1" in
    linux-x86_64) echo x11grab pulse ;;
    windows-x86_64) echo gdigrab ;;
    macos-aarch64) echo avfoundation ;;
    esac
}

# The bundled ffmpeg must have everything videolore needs.
smoke_test() {
    local ff="$1"
    "$ff" -hide_banner -version | head -1
    local enc filters
    enc=$("$ff" -hide_banner -encoders)
    filters=$("$ff" -hide_banner -filters)
    for e in libx264 libx265 libvpx-vp9 libopus libmp3lame $(hw_encoders "$target"); do
        grep -qw "$e" <<<"$enc" || { echo "bundled ffmpeg lacks encoder $e" >&2; exit 1; }
    done
    for f in subtitles amix alimiter psnr afftdn lut3d; do
        grep -qw "$f" <<<"$filters" || { echo "bundled ffmpeg lacks filter $f" >&2; exit 1; }
    done
    if [[ "$product" == screen-spy ]]; then
        local devices
        devices=$("$ff" -hide_banner -devices)
        for d in $(capture_devices "$target"); do
            grep -qw "$d" <<<"$devices" || { echo "bundled ffmpeg lacks capture device $d" >&2; exit 1; }
        done
        for e in aac pcm_s16le; do
            grep -qw "$e" <<<"$enc" || { echo "bundled ffmpeg lacks encoder $e" >&2; exit 1; }
        done
    fi
    echo "smoke test passed: $ff"
}

# Notices and the subtitle font licence shipped with every package.
stage_notices() {
    mkdir -p "$1/notices" "$1/icons"
    # each program names its own components (the player has no speech engine)
    cp "packaging/notices/$pthird" "$1/notices/third-party.txt"
    cp LICENSE "$1/notices/"
    cp "packaging/notices/$pcrates" "$1/notices/"
    # the LUT generator has no ffmpeg and draws no icon of the set
    [[ "$product" != lut-generator ]] || { rmdir "$1/icons"; return 0; }
    cp packaging/ffmpeg.lock "$1/notices/ffmpeg-builds.txt"
    cp assets/icons/LICENSE-Phosphor.txt assets/icons/SOURCE.txt "$1/icons/"
    # the screen recorder draws no subtitles: it carries no subtitle font
    [[ "$product" != screen-spy ]] || return 0
    mkdir -p "$1/fonts"
    cp assets/fonts/OFL.txt assets/fonts/SOURCE.txt "$1/fonts/"
    # the subtitle fonts are compiled into the program: report what they add (REQ-187: at
    # most 25 MB for the scripts added since 2.0.3; the Latin face is the 2.0.3 baseline)
    local added=0 f
    for f in assets/fonts/NotoSansArabic-Bold.ttf assets/fonts/NotoSansDevanagari-Bold.ttf; do
        added=$((added + $(wc -c <"$f")))
    done
    echo "subtitle fonts added in 2.0.4 (Arabic, Devanagari): $added bytes"
    [ "$added" -le $((25 * 1024 * 1024)) ] || { echo "the added fonts exceed 25 MB" >&2; exit 1; }
}

# Absolute path in the form the native tools understand (D:/a/... under Git Bash on
# Windows), safe inside a TOML basic string.
native_path() {
    local p="$1"
    [[ "$p" == /* ]] || p="$PWD/$p"
    if command -v cygpath >/dev/null 2>&1; then cygpath -m "$p"; else printf '%s\n' "$p"; fi
}

# Writes $stage/Packager.toml for cargo-packager (the macOS app).
# cargo-packager reads every relative path from the directory of the config file, so
# every path written here is absolute. Keys and values follow cargo-packager 0.11.8
# (packaging/tools.lock): enum values are camelCase ("editor", "currentUser"), the NSIS
# install mode key is "installMode" (it has no "install-mode" alias), and "name" must be
# set: without it cargo-packager tries to enter the config file as if it were a folder
# to look for a Cargo.toml, and stops with "Not a directory".
packager_config() {
    local root res
    root=$(native_path "$PWD")
    res=$(native_path "$stage/res")
    local resources='"'"$res/notices"'", "'"$res/icons"'"'
    [[ "$product" == screen-spy ]] || resources+=', "'"$res/fonts"'"'
    # the programs run ffmpeg from their own folder; the LUT generator runs none
    local binaries='    { path = "'"$pname"'", main = true },
    { path = "ffmpeg", main = false },
    { path = "ffprobe", main = false },'
    if [[ "$product" == lut-generator ]]; then
        resources='"'"$res/notices"'"'
        binaries='    { path = "'"$pname"'", main = true },'
    fi
    # the editor opens projects; the player is offered for the six video types it plays
    # (REQ-248): macOS lists it under "Open With" with the Viewer role, which never makes
    # it the default by itself
    local assoc=""
    # the screen recorder opens no files: no association; macOS shows its two sound
    # permission texts
    local plist=""
    if [[ "$product" == screen-spy ]]; then
        plist='info-plist-path = "'"$(native_path "$PWD/packaging/macos/screen-spy-info.plist")"'"'
    elif [[ "$product" == lut-generator ]]; then
        : # it takes its pictures from File > Import: no association
    elif [[ "$product" == editor ]]; then
        assoc='file-associations = [
    { extensions = ["vlproj"], name = "videolore project", description = "videolore project", mime-type = "application/x-videolore-project", role = "editor" },
]'
    else
        assoc='file-associations = [
    { extensions = ["mp4", "m4v"], name = "MPEG-4 video", description = "MPEG-4 video", mime-type = "video/mp4", role = "viewer" },
    { extensions = ["mov"], name = "QuickTime movie", description = "QuickTime movie", mime-type = "video/quicktime", role = "viewer" },
    { extensions = ["mkv"], name = "Matroska video", description = "Matroska video", mime-type = "video/x-matroska", role = "viewer" },
    { extensions = ["webm"], name = "WebM video", description = "WebM video", mime-type = "video/webm", role = "viewer" },
    { extensions = ["avi"], name = "AVI video", description = "AVI video", mime-type = "video/x-msvideo", role = "viewer" },
]'
    fi
    mkdir -p "$stage"
    cat >"$stage/Packager.toml" <<TOML
name = "${pname}"
product-name = "${pdisplay}"
identifier = "${pident}"
version = "${VERSION}"
description = "${pdesc}"
authors = ["Andrea Lorenzani"]
publisher = "Andrea Lorenzani"
license-file = "${root}/packaging/notices/$pthird"
out-dir = "$(native_path "$stage/out")"
binaries-dir = "$(native_path "$stage/bin")"
binaries = [
${binaries}
]
icons = ["${root}/assets/icon/icon.png", "${root}/assets/icon/icon.ico", "${root}/assets/icon/icon.icns"]
resources = [${resources}]
formats = ["app"]
${assoc}

[macos]
minimum-system-version = "11.0"
${plist}
TOML
}

# The licence page of the Windows installer reads the file as UTF-8 only when it starts with
# a byte-order mark: the notices have non-ASCII text (REQ-229). It holds the notices of the
# four programs; the copies in the repository stay plain (the programs show them as they are).
windows_licence() {
    mkdir -p "$stage"
    {
        printf '\357\273\277'
        cat packaging/notices/third-party.txt
        printf '\n\n===== videolore player =====\n\n'
        cat packaging/notices/third-party-player.txt
        printf '\n\n===== videolore screen spy =====\n\n'
        cat packaging/notices/third-party-screen-spy.txt
        printf '\n\n===== videolore LUT generator =====\n\n'
        cat packaging/notices/third-party-lut-generator.txt
    } >"$stage/third-party-licence.txt"
}

# The distribution file of the macOS installer: one choice per program, all selected.
mac_distribution() {
    mkdir -p "$stage"
    sed "s/@VERSION@/$VERSION/g" packaging/macos/distribution.xml >"$stage/distribution.xml"
}

# A path in the Windows form NSIS reads.
windows_path() {
    local p="$1"
    [[ "$p" == /* ]] || p="$PWD/$p"
    if command -v cygpath >/dev/null 2>&1; then cygpath -w "$p"; else printf '%s\n' "$p"; fi
}

# nsis_lists NAME INSTALL UNINSTALL: the NSIS lines that copy (into INSTALL) and remove
# (into UNINSTALL) the files of the folder NAME of the payload, so that uninstalling removes
# those files and no others.
nsis_lists() {
    local name="$1" inst="$2" uninst="$3" f dir
    : >"$inst"
    : >"$uninst"
    while IFS= read -r f; do
        dir=$(dirname "$f")
        if [[ "$dir" == . ]]; then dir=""; else dir="\\$(tr / '\\' <<<"$dir")"; fi
        printf 'SetOutPath "$INSTDIR\\%s%s"\nFile "%s"\n' "$name" "$dir" \
            "$(windows_path "$payload/$name/$f")" >>"$inst"
        printf 'Delete "$INSTDIR\\%s\\%s"\n' "$name" "$(tr / '\\' <<<"$f")" >>"$uninst"
    done < <(cd "$payload/$name" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
    # the folders, the deepest first, removed only when they are empty
    while IFS= read -r dir; do
        printf 'RMDir "$INSTDIR\\%s\\%s"\n' "$name" "$(tr / '\\' <<<"$dir")" >>"$uninst"
    done < <(cd "$payload/$name" && find . -mindepth 1 -type d | sed 's|^\./||' | LC_ALL=C sort -r)
    printf 'RMDir "$INSTDIR\\%s"\n' "$name" >>"$uninst"
}

# stage_payload EXE: the folder of one program for the installer: executable, notices, icon.
stage_payload() {
    local folder="${payload:?}/${pname:?}"
    rm -rf "${folder:?}" && mkdir -p "$folder"
    install -m 0755 "$1" "$folder/"
    stage_notices "$folder"
    cp assets/icon/icon-256.png "$folder/$pname.png"
}

# shared_ffmpeg FOLDER...: the four programs must be staged (the FOLDERs of the payload)
# before the installer is made; the shared ffmpeg is added to the payload.
shared_ffmpeg() {
    local d
    for d in "$@"; do
        [[ -d "$payload/$d" ]] || { echo "$payload/$d is missing: package the four programs first" >&2; exit 1; }
    done
    rm -rf "${payload:?}/ffmpeg" && mkdir -p "$payload/ffmpeg"
    cp -R "$ffdir"/. "$payload/ffmpeg/"
    cp packaging/ffmpeg.lock "$payload/ffmpeg/ffmpeg-builds.txt"
}

# appimage APPDIR: the AppImage of an AppDir, with the pinned appimagetool and runtime.
appimage() {
    fetch_tool appimagetool "$stage/appimagetool"
    fetch_tool appimage-runtime "$stage/runtime"
    chmod 0755 "$stage/appimagetool"
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$stage/appimagetool" --no-appstream \
        --runtime-file "$stage/runtime" "$1" "$dist/${pname}-${VERSION}-linux-x86_64.AppImage"
    chmod 0755 "$dist/${pname}-${VERSION}-linux-x86_64.AppImage"
}

# package.sh TARGET --config-only: only writes the configuration files (no ffmpeg, no
# build), so they can be checked on any machine.
if [[ $config_only -eq 1 ]]; then
    case "$target/$product" in
    macos-aarch64/setup) mac_distribution; echo "$stage/distribution.xml" ;;
    macos-aarch64/*) packager_config; echo "$stage/Packager.toml" ;;
    windows-x86_64/setup) windows_licence; echo "$stage/third-party-licence.txt" ;;
    *) echo "--config-only is for macos-aarch64 and windows-x86_64 setup" >&2; exit 2 ;;
    esac
    exit 0
fi

if [[ $stub -eq 1 ]]; then
    [[ "$target" == linux-x86_64 ]] || { echo "--stub is for linux-x86_64" >&2; exit 2; }
    # stub programs stand for the executable and the pinned ffmpeg (nothing is downloaded
    # but appimagetool and its runtime, which are pinned and checked)
    rm -rf "$ffdir" && mkdir -p "$ffdir" "$dist/stub-bin"
    for f in "$ffdir/ffmpeg" "$ffdir/ffprobe" "$dist/stub-bin/$pname"; do
        printf '#!/bin/sh\nexit 0\n' >"$f"
    done
elif [[ ! -d "$ffdir" && "$target" != sources && "$product" != lut-generator ]]; then
    scripts/fetch-ffmpeg.sh "$target" "$ffdir"
fi

case "$target" in
linux-x86_64)
    exe="target/release/$pname"
    [[ $stub -eq 0 ]] || exe="$dist/stub-bin/$pname"
    if [[ "$product" == setup ]]; then
        # --- the one installer: the staged programs, the shared ffmpeg and their manifest
        shared_ffmpeg videolore videolore-player videolore-screen-spy videolore-lut-generator
        (cd "$payload" && find . -type f ! -name manifest.sha256 | sed 's|^\./||' | LC_ALL=C sort |
            while IFS= read -r f; do printf '%s  %s\n' "$(sha256 "$f")" "$f"; done >manifest.sha256)
        appdir="${stage:?}/AppDir"
        rm -rf "${stage:?}" && mkdir -p "$appdir/usr/bin" "$appdir/usr/share/$pname/notices"
        install -m 0755 "$exe" "$appdir/usr/bin/$pname"
        cp LICENSE "packaging/notices/$pcrates" "$appdir/usr/share/$pname/notices/"
        cp "packaging/notices/$pthird" "$appdir/usr/share/$pname/notices/third-party.txt"
        cp -R "$payload" "$appdir/payload"
        cp assets/icon/icon-256.png "$appdir/$pname.png"
        cat >"$appdir/AppRun" <<APPRUN
#!/bin/sh
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\$HERE/usr/bin/$pname" --payload "\$HERE/payload" "\$@"
APPRUN
        chmod 0755 "$appdir/AppRun"
        cat >"$appdir/$pname.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$pdisplay
Comment=Install videolore, videolore player, screen spy and LUT generator
Exec=$pname
Icon=$pname
Terminal=false
Categories=AudioVideo;Video;
DESKTOP
        appimage "$appdir"
    else
    if [[ $stub -eq 0 ]]; then
    if [[ "$product" != lut-generator ]]; then
    smoke_test "$ffdir/ffmpeg"
    # The video hardware libraries (libva, libcuda, libvpl) come from the system at run
    # time: the bundled ffmpeg must be dynamically linked against glibc to load them.
    file -L "$ffdir/ffmpeg" | grep -q "dynamically linked" ||
        { echo "the bundled ffmpeg is not dynamically linked: video hardware cannot load" >&2; exit 1; }
    fi
    # The packages must run on current Ubuntu LTS and Fedora: refuse an executable that
    # needs a newer glibc than Ubuntu 24.04's 2.39.
    max_glibc="2.39"
    need=$(objdump -T "$exe" | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sed 's/GLIBC_//' | sort -V | tail -1)
    if [[ "$(printf '%s\n%s\n' "$need" "$max_glibc" | sort -V | tail -1)" != "$max_glibc" ]]; then
        echo "$pname needs glibc $need, newer than $max_glibc" >&2; exit 1
    fi
    echo "glibc needed: $need (limit $max_glibc)"
    fi
    # --- AppImage: hand-built AppDir + appimagetool with the pinned static runtime
    appdir="$stage/AppDir"
    rm -rf "$stage" && mkdir -p "$appdir/usr/bin" "$appdir/usr/share/$pname"
    install -m 0755 "$exe" "$appdir/usr/bin/$pname"
    # the programs that run ffmpeg carry it
    ffbins=("$ffdir/ffmpeg" "$ffdir/ffprobe")
    [[ "$product" != lut-generator ]] || ffbins=()
    [[ ${#ffbins[@]} -eq 0 ]] || install -m 0755 "${ffbins[@]}" "$appdir/usr/bin/"
    stage_notices "$appdir/usr/share/$pname"
    # all the products use the editor's icon artwork (they differ by name and identifier)
    cp assets/icon/icon-256.png "$appdir/$pname.png"
    cat >"$appdir/AppRun" <<APPRUN
#!/bin/sh
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\$HERE/usr/bin/$pname" "\$@"
APPRUN
    chmod 0755 "$appdir/AppRun"
    if [[ "$product" == screen-spy ]]; then
        cp packaging/linux/screen-spy.desktop "$appdir/$pname.desktop"
    elif [[ "$product" == lut-generator ]]; then
        cp packaging/linux/lut-generator.desktop "$appdir/$pname.desktop"
    elif [[ "$product" == player ]]; then
        cat >"$appdir/$pname.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$pdisplay
Comment=Watch a video, with its 360 view and subtitles
Exec=$pname %f
Icon=$pname
Terminal=false
Categories=AudioVideo;Player;Video;
MimeType=video/mp4;video/quicktime;video/x-matroska;video/webm;video/x-m4v;video/x-msvideo;
DESKTOP
    else
        cat >"$appdir/$pname.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=videolore
Comment=Edit short videos for social media
Exec=videolore %f
Icon=videolore
Terminal=false
Categories=AudioVideo;Video;AudioVideoEditing;
MimeType=application/x-videolore-project;
DESKTOP
    fi
    appimage "$appdir"
    # --- tar.gz (a stub run makes one too, to check its content): a folder that runs by double-clicking `$pname`
    top="${pname}-${VERSION}-linux-x86_64"
    folder="$stage/$top"
    mkdir -p "$folder"
    install -m 0755 "$exe" ${ffbins[@]+"${ffbins[@]}"} "$folder/"
    stage_notices "$folder"
    cp assets/icon/icon-256.png "$folder/$pname.png"
    # A launcher and a desktop entry: file managers that do not start an extracted program
    # on double-click can start it from the launcher or from the entry (REQ-231).
    sed "s/@NAME@/$pname/g" packaging/linux/launcher.sh >"$folder/$pname.sh"
    chmod 0755 "$folder/$pname.sh"
    sed -e "s/@NAME@/$pname/g" -e "s/@DISPLAY@/$pdisplay/g" packaging/linux/launcher.desktop >"$folder/$pname.desktop"
    chmod 0755 "$folder/$pname.desktop"
    if [[ "$product" == screen-spy ]]; then
        cat >"$folder/README.txt" <<README
videolore screen spy ${VERSION} for Linux (x86_64)

Double-click "videolore-screen-spy" in this folder to start it, or run
./videolore-screen-spy from a terminal in this folder.

If double-clicking does not start it, right-click "videolore-screen-spy" and choose "Run",
or double-click "videolore-screen-spy.sh" (a launcher) or "videolore-screen-spy.desktop" (a
menu entry for file managers that start those).

It records one screen of an X11 session (or XWayland) with the computer sound and the
microphone. Recording on a Wayland session is not possible yet. To uninstall, delete this
folder.
README
    elif [[ "$product" == lut-generator ]]; then
        cat >"$folder/README.txt" <<README
videolore LUT generator ${VERSION} for Linux (x86_64)

Double-click "videolore-lut-generator" in this folder to start it, or run
./videolore-lut-generator from a terminal in this folder.

If double-clicking does not start it, right-click "videolore-lut-generator" and choose "Run",
or double-click "videolore-lut-generator.sh" (a launcher) or "videolore-lut-generator.desktop"
(a menu entry for file managers that start those).

It makes a LUT file from a picture. It never changes your pictures. To uninstall, delete this
folder.
README
    elif [[ "$product" == player ]]; then
        # the player does not add itself to the application menu: it says how to start
        cat >"$folder/README.txt" <<README
videolore player ${VERSION} for Linux (x86_64)

Double-click "videolore-player" in this folder to start it, or run
./videolore-player some-video.mp4 from a terminal in this folder.

If double-clicking does not start it, right-click "videolore-player" and choose "Run", or
double-click "videolore-player.sh" (a launcher) or "videolore-player.desktop" (a menu entry
for file managers that start those).

videolore player plays your videos one after the other. It never changes your files. To uninstall,
delete this folder.
README
    else
    : >"$folder/.videolore-bundle"
    cat >"$folder/README.txt" <<README
videolore ${VERSION} for Linux (x86_64)

Double-click "videolore" in this folder to start it. The first start adds videolore to
your application menu and lets you open .vlproj projects with a double-click.

If double-clicking does not start it, right-click "videolore" and choose "Run", or run
./videolore once from a terminal in this folder. A launcher ("videolore.sh") and a menu entry
("videolore.desktop") are in the folder too, for file managers that start those instead.

To uninstall: use "Remove from application menu" in videolore's About screen, then delete
this folder. Your projects are never touched.
README
    fi
    tar -C "$stage" --owner=0 --group=0 -czf "$dist/${pname}-${VERSION}-linux-x86_64.tar.gz" "$top"
    stage_payload "$exe"
    fi
    ;;
windows-x86_64)
    if [[ "$product" != lut-generator ]]; then
        smoke_test "$ffdir/ffmpeg.exe"
        compgen -G "$ffdir/*.dll" >/dev/null ||
            { echo "the Windows ffmpeg build has no DLLs in $ffdir: it would not start" >&2; exit 1; }
    fi
    if [[ "$product" == setup ]]; then
        # --- the one installer (NSIS): a component page, all programs selected
        shared_ffmpeg videolore videolore-player videolore-screen-spy videolore-lut-generator
        rm -rf "${stage:?}" && mkdir -p "$stage/gen"
        windows_licence
        for name in videolore videolore-player videolore-screen-spy videolore-lut-generator ffmpeg; do
            nsis_lists "$name" "$stage/gen/install-$name.nsh" "$stage/gen/uninstall-$name.nsh"
        done
        # the pinned NSIS toolchain: a changed file fails the build (REQ-228)
        fetch_tool nsis "$stage/nsis.zip"
        7z x -y -o"$stage/nsis" "$stage/nsis.zip" >/dev/null
        makensis=$(find "$stage/nsis" -maxdepth 2 -name makensis.exe | head -1)
        [[ -n "$makensis" ]] || { echo "no makensis.exe in the NSIS archive" >&2; exit 1; }
        MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' "$makensis" -V2 \
            "-DVERSION=$VERSION" \
            "-DGEN=$(windows_path "$stage/gen")" \
            "-DLICENCE=$(windows_path "$stage/third-party-licence.txt")" \
            "-DICON=$(windows_path assets/icon/icon.ico)" \
            "-DOUTFILE=$(windows_path "$dist/${pname}-${VERSION}-windows-x86_64.exe")" \
            "$(windows_path packaging/windows-installer.nsi)"
    else
        # --- the program alone: a zip of its folder with its own ffmpeg, no installer
        stage_payload "target/release/$pname.exe"
        top="${pname}-${VERSION}-windows-x86_64"
        rm -rf "${stage:?}" && mkdir -p "$stage"
        cp -R "$payload/$pname" "$stage/$top"
        [[ "$product" == lut-generator ]] || cp -R "$ffdir"/. "$stage/$top/"
        out="$PWD/$dist/${pname}-${VERSION}-windows-x86_64.zip"
        rm -f "${out:?}"
        (cd "$stage" && 7z a -tzip -bso0 "$out" "$top")
    fi
    ;;
macos-aarch64)
    [[ "$product" == lut-generator ]] || smoke_test "$ffdir/ffmpeg"
    if [[ "$product" == setup ]]; then
        # --- the one installer: a package with one choice per program
        shared_ffmpeg "videolore.app" "videolore player.app" "videolore screen spy.app" \
            "videolore LUT generator.app"
        rm -rf "${stage:?}" && mkdir -p "$stage/components"
        mac_distribution
        for pair in "videolore:videolore:io.github.andrealorenzani.videolore" \
            "videolore-player:videolore player:io.github.andrealorenzani.videolore-player" \
            "videolore-screen-spy:videolore screen spy:io.github.andrealorenzani.videolore-screen-spy" \
            "videolore-lut-generator:videolore LUT generator:io.github.andrealorenzani.videolore-lut-generator"; do
            IFS=: read -r name display ident <<<"$pair"
            pkgbuild --component "$payload/$display.app" --install-location /Applications \
                --identifier "$ident" --version "$VERSION" "$stage/components/$name.pkg"
        done
        pkgbuild --root "$payload/ffmpeg" --identifier io.github.andrealorenzani.videolore.ffmpeg \
            --version "$VERSION" --install-location "/Library/Application Support/videolore/ffmpeg" \
            "$stage/components/videolore-ffmpeg.pkg"
        productbuild --distribution "$stage/distribution.xml" --package-path "$stage/components" \
            "$dist/${pname}-${VERSION}-macos-aarch64.pkg"
    else
        rm -rf "${stage:?}" && mkdir -p "$stage/bin" "$stage/res"
        cp "target/release/$pname" "$stage/bin/"
        [[ "$product" == lut-generator ]] || cp "$ffdir/ffmpeg" "$ffdir/ffprobe" "$stage/bin/"
        stage_notices "$stage/res"
        packager_config
        cargo packager --release --config "$stage/Packager.toml"
        built=$(find "$stage/out" -maxdepth 2 -name '*.app' -type d | head -1)
        [[ -n "$built" ]] || { echo "cargo-packager made no .app in $stage/out" >&2; exit 1; }
        mkdir -p "$stage/app" "$payload"
        app="$stage/app/$pdisplay.app"
        cp -R "$built" "$app"
        # ad-hoc re-seal so the nested ffmpeg/ffprobe are covered by the bundle signature
        codesign --force --deep --sign - "$app"
        codesign --verify --deep "$app"
        [[ "$product" == lut-generator ]] || smoke_test "$app/Contents/MacOS/ffmpeg"
        ditto -c -k --keepParent "$app" "$dist/${pname}-${VERSION}-macos-aarch64.zip"
        # the installer's copy uses the shared ffmpeg
        staged="${payload:?}/${pdisplay:?}.app"
        rm -rf "${staged:?}"
        cp -R "$app" "$staged"
        rm -f "${staged:?}/Contents/MacOS/ffmpeg" "${staged:?}/Contents/MacOS/ffprobe"
        codesign --force --deep --sign - "$staged"
    fi
    ;;
sources)
    # Corresponding source of the bundled third-party programs (GPL compliance).
    src="$dist/stage-sources/videolore-${VERSION}-third-party-source"
    rm -rf "$dist/stage-sources" && mkdir -p "$src"
    for t in linux-x86_64 windows-x86_64 macos-aarch64; do
        url=$(lockval packaging/ffmpeg.lock "$t" source)
        file="$src/ffmpeg-source-$(basename "$url")"
        if [[ ! -f "$file" ]]; then
            curl -fsSL --retry 3 --retry-delay 5 --retry-all-errors -o "$file" "$url"
            want=$(lockval packaging/ffmpeg.lock "$t" source_sha256)
            if [[ -n "$want" && "$(sha256 "$file")" != "$want" ]]; then
                echo "checksum mismatch for $url" >&2
                exit 1
            fi
            if [[ "$url" == https://ffmpeg.org/* ]]; then
                curl -fsSL --retry 3 --retry-delay 5 --retry-all-errors -o "$file.asc" "$url.asc" || rm -f "$file.asc"
            fi
        fi
        repo=$(lockval packaging/ffmpeg.lock "$t" build_scripts)
        commit=$(lockval packaging/ffmpeg.lock "$t" build_scripts_commit)
        out="$src/build-scripts-$(basename "$repo")-$commit.tar.gz"
        if [[ ! -f "$out" ]]; then
            git clone --quiet --filter=blob:none "$repo" "$dist/stage-sources/repo-$commit"
            git -C "$dist/stage-sources/repo-$commit" archive --format=tar.gz -o "$PWD/$out" "$commit"
        fi
    done
    cp packaging/ffmpeg.lock "$src/ffmpeg-builds.txt"
    cp packaging/notices/third-party.txt "$src/"
    cp assets/fonts/OFL.txt assets/fonts/SOURCE.txt "$src/"
    cp assets/icons/LICENSE-Phosphor.txt "$src/LICENSE-Phosphor-Icons.txt"
    cat >"$src/README.txt" <<README
Third-party source code for videolore ${VERSION}

- ffmpeg-source-*: the FFmpeg source code of the bundled ffmpeg and ffprobe builds
  (see ffmpeg-builds.txt for which build each platform ships).
- build-scripts-*: the scripts that produced those builds, at the exact commit used.
  They name and pin the version of every library compiled into ffmpeg (x264, x265,
  libass, ...), and download their sources.
- SOURCE.txt / OFL.txt: the subtitle font (Noto Sans Bold) and its licence.
- LICENSE-Phosphor-Icons.txt: the licence of the icons of both programs (MIT).
- third-party.txt: the notices shown in videolore, including the written offer.
README
    tar -C "$dist/stage-sources" -cJf "$dist/videolore-${VERSION}-third-party-source.tar.xz" \
        "videolore-${VERSION}-third-party-source"
    ;;
*)
    echo "unknown target $target" >&2
    exit 2
    ;;
esac
ls -l "$dist"/"$pname"-"${VERSION}"-*
