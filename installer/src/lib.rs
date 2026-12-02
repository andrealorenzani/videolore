// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The Linux installer of the four programs (REQ-388, REQ-401): it asks which programs to install,
//! copies them with the shared ffmpeg under the user's data folder, adds their menu
//! entries and file types, and removes only what it installed. Without a window it runs
//! from the command line (`--install`, `--uninstall`). No network, no shell.

pub mod cli;
pub mod install;
pub mod payload;
pub mod ui;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What the installer takes from the computer it runs on (replaced in tests).
pub trait System {
    /// An environment variable.
    fn env(&self, key: &str) -> Option<OsString>;
    /// The folder of the running executable.
    fn exe_dir(&self) -> Option<PathBuf>;
    /// The user's data folder (`~/.local/share`).
    fn data_dir(&self) -> Option<PathBuf>;
    /// Asks the desktop to read the menu entries and file types again.
    fn refresh(&self, data_dir: &Path);
    /// Shows the window until it is closed.
    fn window(&self, setup: ui::Setup) -> Result<(), String>;
}

/// The real computer.
#[derive(Debug, Clone, Copy)]
pub struct Real;

impl System for Real {
    fn env(&self, key: &str) -> Option<OsString> {
        std::env::var_os(key)
    }

    fn exe_dir(&self) -> Option<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
    }

    fn data_dir(&self) -> Option<PathBuf> {
        // the programs look for the shared ffmpeg under $HOME/.local/share (ADR-295)
        directories::BaseDirs::new().map(|b| b.home_dir().join(".local").join("share"))
    }

    fn refresh(&self, data_dir: &Path) {
        videolore::desktop::refresh_databases(data_dir);
    }

    fn window(&self, setup: ui::Setup) -> Result<(), String> {
        eframe::run_native(
            ui::TITLE,
            native_options(),
            Box::new(|_cc| Ok(Box::new(setup))),
        )
        .map_err(|e| e.to_string())
    }
}

/// The window options of the installer.
pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(ui::TITLE)
            .with_app_id("videolore-setup")
            .with_icon(std::sync::Arc::new(videolore::app_icon()))
            .with_inner_size(ui::SIZE),
        ..Default::default()
    }
}

/// The folder with the files to install: `--payload`, else `payload/` in the AppImage, else
/// `payload/` next to the installer.
pub fn payload_dir(given: Option<PathBuf>, system: &dyn System) -> Option<PathBuf> {
    given.or_else(|| {
        [system.env("APPDIR").map(PathBuf::from), system.exe_dir()]
            .into_iter()
            .flatten()
            .map(|d| d.join("payload"))
            .find(|d| d.is_dir())
    })
}

/// Runs the installer with `args` (without the program name).
pub fn run(args: Vec<OsString>, system: &dyn System) -> ExitCode {
    match cli::run(args, system, &mut |line| println!("{line}")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("videolore-setup: {e}");
            ExitCode::FAILURE
        }
    }
}
