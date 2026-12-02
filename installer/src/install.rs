// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Installing and removing, all under the user's data folder: the programs and the shared
//! ffmpeg in `videolore/<folder>`, their menu entries, icons and the project file type, and
//! the record of the installed files (`videolore/install.json`), which is all that
//! uninstalling removes. Projects and recordings are never touched.

use crate::payload::{FFMPEG, Payload, PayloadError, is_safe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use videolore::desktop;

/// The folder of the installation under the data folder.
pub const ROOT: &str = "videolore";
/// The record of what was installed, in [`ROOT`].
pub const RECORD: &str = "install.json";
/// The file that marks a folder as made by this installer.
pub const MARKER: &str = ".videolore-setup";
/// Largest record read.
const MAX_RECORD: u64 = 1 << 20;

/// A program the installer offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Program {
    Editor,
    Player,
    ScreenSpy,
    LutGenerator,
}

impl Program {
    pub const ALL: [Program; 4] = [
        Program::Editor,
        Program::Player,
        Program::ScreenSpy,
        Program::LutGenerator,
    ];

    /// The name of the executable and of its folder.
    pub fn id(self) -> &'static str {
        match self {
            Program::Editor => "videolore",
            Program::Player => "videolore-player",
            Program::ScreenSpy => "videolore-screen-spy",
            Program::LutGenerator => "videolore-lut-generator",
        }
    }

    /// The name shown to the user.
    pub fn title(self) -> &'static str {
        match self {
            Program::Editor => "videolore (video editor)",
            Program::Player => "videolore player",
            Program::ScreenSpy => "videolore screen spy (screen recorder)",
            Program::LutGenerator => "videolore LUT generator (colour looks)",
        }
    }

    /// The word of the command line.
    pub fn from_word(word: &str) -> Option<Program> {
        match word {
            "editor" => Some(Program::Editor),
            "player" => Some(Program::Player),
            "screen-spy" => Some(Program::ScreenSpy),
            "lut-generator" => Some(Program::LutGenerator),
            _ => None,
        }
    }

    /// The menu entry of the program installed at `exe`.
    pub fn desktop_entry(self, exe: &Path) -> String {
        let quoted = desktop::quote_exec(exe);
        match self {
            Program::Editor => desktop::desktop_entry(exe),
            Program::Player => format!(
                "[Desktop Entry]\nType=Application\nName=videolore player\n\
                 Comment=Watch a video, with its 360 view and subtitles\n\
                 Exec={quoted} %f\nIcon=videolore-player\nTerminal=false\n\
                 Categories=AudioVideo;Player;Video;\n\
                 MimeType=video/mp4;video/quicktime;video/x-matroska;video/webm;video/x-m4v;video/x-msvideo;\n"
            ),
            Program::ScreenSpy => format!(
                "[Desktop Entry]\nType=Application\nName=videolore screen spy\n\
                 Comment=Record the screen with the computer sound and the microphone\n\
                 Exec={quoted}\nIcon=videolore-screen-spy\nTerminal=false\n\
                 Categories=AudioVideo;Video;Recorder;\n"
            ),
            Program::LutGenerator => format!(
                "[Desktop Entry]\nType=Application\nName=videolore LUT generator\n\
                 Comment=Create a LUT file from a picture\n\
                 Exec={quoted}\nIcon=videolore-lut-generator\nTerminal=false\n\
                 Categories=Graphics;Photography;\n"
            ),
        }
    }

    /// The desktop files of the program installed under `data`: path relative to the data
    /// folder and content.
    fn desktop_files(self, data: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let id = self.id();
        let exe = data.join(ROOT).join(id).join(id);
        let mut v = vec![
            (
                PathBuf::from(format!("applications/{id}.desktop")),
                self.desktop_entry(&exe).into_bytes(),
            ),
            (
                PathBuf::from(format!("icons/hicolor/256x256/apps/{id}.png")),
                desktop::ICON_PNG.to_vec(),
            ),
        ];
        if self == Program::Editor {
            v.push((
                PathBuf::from("mime/packages/videolore.xml"),
                desktop::mime_xml().into_bytes(),
            ));
        }
        v
    }
}

/// What is installed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    pub programs: BTreeSet<Program>,
    /// Every installed file, relative to the data folder.
    pub files: BTreeSet<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}")]
    Payload(#[from] PayloadError),
    #[error("writing {0} failed: {1}")]
    Write(PathBuf, io::Error),
    #[error("choose at least one program")]
    Nothing,
    #[error("{0} already exists and was not made by this installer: it is left as it is")]
    Foreign(PathBuf),
    #[error("the installation record {0} is damaged")]
    Record(PathBuf),
    #[error("videolore was not installed here by this installer")]
    NotInstalled,
}

fn record_path(data: &Path) -> PathBuf {
    data.join(ROOT).join(RECORD)
}

/// The record of the installation under `data`; `None` when there is none.
pub fn read_record(data: &Path) -> Result<Option<Record>, InstallError> {
    let path = record_path(data);
    let size = match std::fs::metadata(&path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(InstallError::Write(path, e)),
    };
    let damaged = || InstallError::Record(path.clone());
    if size > MAX_RECORD {
        return Err(damaged());
    }
    let text = std::fs::read(&path).map_err(|_| damaged())?;
    let record: Record = serde_json::from_slice(&text).map_err(|_| damaged())?;
    // a changed record must not name a file outside the data folder
    if record.files.iter().all(|f| is_safe(f)) {
        Ok(Some(record))
    } else {
        Err(damaged())
    }
}

/// Writes `content` to `path` through a temporary file next to it, so that a program that
/// is running is replaced and a half-written file is never left under its name.
fn put(path: &Path, from: Source<'_>) -> Result<(), InstallError> {
    let fail = |e: io::Error| InstallError::Write(path.to_path_buf(), e);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(fail(io::ErrorKind::InvalidInput.into()));
    };
    std::fs::create_dir_all(dir).map_err(fail)?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(".videolore-new");
    let temp = dir.join(temp);
    let _ = std::fs::remove_file(&temp);
    let written = match from {
        Source::File(f) => std::fs::copy(f, &temp).map(|_| ()),
        Source::Bytes(b) => std::fs::write(&temp, b),
    };
    written
        .and_then(|()| std::fs::rename(&temp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            fail(e)
        })
}

enum Source<'a> {
    File(&'a Path),
    Bytes(&'a [u8]),
}

/// A folder this installer may write into: absent, empty or marked as its own.
fn free_for_us(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(mut entries) => entries.next().is_none() || dir.join(MARKER).is_file(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Installs `programs` (and the shared ffmpeg) from `payload` under `data`. Every file is
/// checked against the manifest before the first one is copied. `progress` gets the share
/// done, 0 to 1. Programs installed before stay.
pub fn install(
    payload: &Payload,
    programs: &BTreeSet<Program>,
    data: &Path,
    version: &str,
    progress: &mut dyn FnMut(f32),
) -> Result<Record, InstallError> {
    if programs.is_empty() {
        return Err(InstallError::Nothing);
    }
    let mut record = read_record(data)?.unwrap_or_default();
    let folders: Vec<&str> = programs
        .iter()
        .map(|p| p.id())
        .chain(std::iter::once(FFMPEG))
        .collect();
    let mut files = Vec::new();
    for folder in &folders {
        let dir = data.join(ROOT).join(folder);
        if !free_for_us(&dir) {
            return Err(InstallError::Foreign(dir));
        }
        files.extend(payload.folder(folder)?);
    }
    // checking and copying count one step each for every file
    let steps = (files.len() * 2) as f32;
    for (n, f) in files.iter().enumerate() {
        payload.verify(f)?;
        progress((n + 1) as f32 / steps);
    }
    // the record is written first with everything about to be written, so that a copy that
    // stops half way can still be removed
    record.version = version.to_string();
    record.programs.extend(programs);
    let desktop: Vec<(PathBuf, Vec<u8>)> = programs
        .iter()
        .flat_map(|p| p.desktop_files(data))
        .collect();
    record
        .files
        .extend(files.iter().map(|f| Path::new(ROOT).join(f)));
    record
        .files
        .extend(folders.iter().map(|f| Path::new(ROOT).join(f).join(MARKER)));
    record.files.extend(desktop.iter().map(|(p, _)| p.clone()));
    let json =
        serde_json::to_vec_pretty(&record).map_err(|_| InstallError::Record(record_path(data)))?;
    put(&record_path(data), Source::Bytes(&json))?;
    for folder in &folders {
        put(
            &data.join(ROOT).join(folder).join(MARKER),
            Source::Bytes(version.as_bytes()),
        )?;
    }
    for (n, f) in files.iter().enumerate() {
        let to = data.join(ROOT).join(f);
        put(&to, Source::File(&payload.root.join(f)))?;
        progress((files.len() + n + 1) as f32 / steps);
    }
    for (path, content) in &desktop {
        put(&data.join(path), Source::Bytes(content))?;
    }
    Ok(record)
}

/// Removes everything the record names, then the folders of the installation that are left
/// empty. Files the installer did not make stay, with their folders.
pub fn uninstall(data: &Path) -> Result<Record, InstallError> {
    let record = read_record(data)?.ok_or(InstallError::NotInstalled)?;
    let mut folders = BTreeSet::new();
    for f in &record.files {
        let path = data.join(f);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(InstallError::Write(path, e));
            }
            _ => {}
        }
        if f.starts_with(ROOT) {
            folders.extend(
                f.ancestors()
                    .skip(1)
                    .filter(|a| a.starts_with(ROOT))
                    .map(Path::to_path_buf),
            );
        }
    }
    let path = record_path(data);
    std::fs::remove_file(&path).map_err(|e| InstallError::Write(path, e))?;
    // the deepest first; a folder with other files in it is not empty and stays
    for dir in folders.iter().rev() {
        let _ = std::fs::remove_dir(data.join(dir));
    }
    let _ = std::fs::remove_dir(data.join(ROOT));
    Ok(record)
}
