// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! videolore LUT generator: a picture, simple colour tools, and the LUT file they make
//! (REQ-393 to REQ-401). It starts no process and uses no network.

#![forbid(unsafe_code)]

pub mod app;
pub mod export;
pub mod picture_io;
pub mod ui;
pub mod worker;

use eframe::egui;

/// The window with the sample picture and the system's file dialogs.
pub fn real_app() -> ui::GeneratorApp {
    ui::GeneratorApp::new(app::App::new(Box::new(app::NativeDialogs)))
}

pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("videolore LUT generator")
            .with_app_id("videolore-lut-generator")
            .with_icon(std::sync::Arc::new(videolore::app_icon()))
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    }
}
