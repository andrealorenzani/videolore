// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The window: a page to choose the programs (and, when videolore is installed, to remove
//! it), a progress page while the files are copied on a thread of their own, and a last
//! page that says how it ended.

use crate::cli::VERSION;
use crate::install::{self, Program, Record};
use crate::payload::Payload;
use eframe::egui::{self, Button, ProgressBar, Ui};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub const TITLE: &str = "videolore setup";
pub const SIZE: [f32; 2] = [520.0, 340.0];
pub const CHOOSE: &str = "Choose the programs to install";
pub const FFMPEG_NOTE: &str = "ffmpeg is installed once for all of them. Everything goes into \
    your home folder; no administrator password is needed.";
pub const INSTALL: &str = "Install";
pub const UNINSTALL: &str = "Uninstall";
pub const UNINSTALL_NOTE: &str = "Uninstall removes the installed programs only. Your projects \
    and recordings are never deleted.";
pub const NONE_CHOSEN: &str = "Choose at least one program";
pub const COPYING: &str = "Copying the files…";
pub const DONE: &str = "Done. The programs are in your application menu.";
pub const REMOVED: &str = "videolore was removed. Your projects and recordings are untouched.";
pub const CLOSE: &str = "Close";
pub const BACK: &str = "Back";

/// What the copying thread reports.
enum Message {
    Progress(f32),
    End(Result<Record, String>),
}

/// The page on screen.
pub enum Page {
    Choose,
    Copying(f32),
    /// The text of the end, and whether it went well.
    End(String, bool),
}

/// The state of the window.
pub struct Setup {
    payload: Result<Payload, String>,
    data: PathBuf,
    pub chosen: BTreeSet<Program>,
    pub installed: Option<Record>,
    pub page: Page,
    work: Option<Receiver<Message>>,
}

impl Setup {
    /// All three programs are chosen to start with (REQ-388).
    pub fn new(
        payload: Result<Payload, String>,
        data: PathBuf,
        installed: Option<Record>,
    ) -> Setup {
        Setup {
            payload,
            data,
            chosen: Program::ALL.into(),
            installed,
            page: Page::Choose,
            work: None,
        }
    }

    /// Starts copying the chosen programs on a thread.
    pub fn start_install(&mut self) {
        let payload = match &self.payload {
            Ok(p) => p.clone(),
            Err(e) => {
                self.page = Page::End(e.clone(), false);
                return;
            }
        };
        let (data, chosen) = (self.data.clone(), self.chosen.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = install::install(&payload, &chosen, &data, VERSION, &mut |p| {
                let _ = tx.send(Message::Progress(p));
            });
            let _ = tx.send(Message::End(result.map_err(|e| e.to_string())));
        });
        self.work = Some(rx);
        self.page = Page::Copying(0.0);
    }

    /// Removes what the installer installed.
    pub fn uninstall(&mut self) {
        self.page = match install::uninstall(&self.data) {
            Ok(_) => {
                self.installed = None;
                Page::End(REMOVED.into(), true)
            }
            Err(e) => Page::End(e.to_string(), false),
        };
    }

    /// Takes what the copying thread reported.
    pub fn poll(&mut self) {
        let Some(work) = &self.work else {
            return;
        };
        for m in work.try_iter().collect::<Vec<_>>() {
            match m {
                Message::Progress(p) => self.page = Page::Copying(p),
                Message::End(result) => {
                    self.page = match result {
                        Ok(record) => {
                            self.installed = Some(record);
                            Page::End(DONE.into(), true)
                        }
                        Err(e) => Page::End(e, false),
                    };
                    self.work = None;
                }
            }
        }
    }

    /// Draws the page.
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        ui.heading(format!("videolore {VERSION}"));
        ui.separator();
        match &self.page {
            Page::Choose => self.choose(ui),
            Page::Copying(share) => {
                ui.label(COPYING);
                ui.add(ProgressBar::new(*share).show_percentage());
                ui.ctx().request_repaint_after(Duration::from_millis(50));
            }
            Page::End(text, good) => {
                let (text, good) = (text.clone(), *good);
                if good {
                    ui.label(text);
                } else {
                    ui.colored_label(ui.visuals().error_fg_color, text);
                }
                ui.horizontal(|ui| {
                    if ui.button(CLOSE).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if !good && ui.button(BACK).clicked() {
                        self.page = Page::Choose;
                    }
                });
            }
        }
    }

    fn choose(&mut self, ui: &mut Ui) {
        ui.label(CHOOSE);
        for p in Program::ALL {
            let mut on = self.chosen.contains(&p);
            if ui.checkbox(&mut on, p.title()).changed() {
                if on {
                    self.chosen.insert(p);
                } else {
                    self.chosen.remove(&p);
                }
            }
        }
        ui.weak(FFMPEG_NOTE);
        ui.add_space(8.0);
        if ui
            .add_enabled(!self.chosen.is_empty(), Button::new(INSTALL))
            .on_disabled_hover_text(NONE_CHOSEN)
            .clicked()
        {
            self.start_install();
        }
        if self.installed.is_some() {
            ui.separator();
            ui.weak(UNINSTALL_NOTE);
            if ui.button(UNINSTALL).clicked() {
                self.uninstall();
            }
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| self.show(ui));
    }
}
