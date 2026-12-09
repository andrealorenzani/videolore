// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The window: the menu bar, the picture in the main area and every colour tool on the right.

use crate::app::{App, ExportChoice};
use crate::export::SIZES;
use eframe::egui::{self, Button, Key, KeyboardShortcut, Modifiers, Slider, TextureHandle};
use videolore::grade::{Adjust, LIMIT, Range, Tune};
use videolore::lut::write::Format;

pub const FILE: &str = "File";
pub const EDIT: &str = "Edit";
pub const HELP: &str = "Help";
pub const IMPORT_IMAGE: &str = "Import image…";
pub const IMPORT_PAIR: &str = "Import pair…";
pub const EXPORT_LUT: &str = "Export LUT…";
pub const SEND_LUT: &str = "Send LUT to videolore";
pub const UNDO: &str = "Undo";
pub const ABOUT: &str = "About";
pub const TUNE: &str = "Tune image";
pub const COLOUR: &str = "Colour";
pub const RESET_TUNE: &str = "Reset tune";
pub const RESET_COLOUR: &str = "Reset colour";
pub const EXPORT: &str = "Export";
pub const CANCEL: &str = "Cancel";
pub const REPLACE: &str = "Replace";
pub const CLOSE: &str = "Close";

pub struct GeneratorApp {
    pub app: App,
    pub range: Range,
    pub about: bool,
    texture: Option<TextureHandle>,
}

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32) {
    ui.add(
        Slider::new(value, -LIMIT..=LIMIT)
            .step_by(1.0)
            .fixed_decimals(0)
            .text(label),
    );
}

impl GeneratorApp {
    pub fn new(app: App) -> GeneratorApp {
        GeneratorApp {
            app,
            range: Range::Red,
            about: false,
            texture: None,
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(FILE, |ui| {
                if ui.button(IMPORT_IMAGE).clicked() {
                    self.app.import_image();
                }
                if ui.button(IMPORT_PAIR).clicked() {
                    self.app.import_pair();
                }
                if ui.button(EXPORT_LUT).clicked() {
                    self.app.open_export();
                }
                if ui.button(SEND_LUT).clicked() {
                    self.app.send_to_editor();
                }
            });
            ui.menu_button(EDIT, |ui| {
                if ui
                    .add_enabled(self.app.can_undo(), Button::new(UNDO))
                    .clicked()
                {
                    self.app.undo();
                }
            });
            ui.menu_button(HELP, |ui| {
                if ui.button(ABOUT).clicked() {
                    self.about = true;
                }
            });
        });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.heading(TUNE);
        let t = &mut self.app.grade.tune;
        slider(ui, "Brightness", &mut t.brightness);
        slider(ui, "Contrast", &mut t.contrast);
        slider(ui, "Saturation", &mut t.saturation);
        slider(ui, "Ambience", &mut t.ambience);
        slider(ui, "Highlights", &mut t.highlights);
        slider(ui, "Shadows", &mut t.shadows);
        if ui.button(RESET_TUNE).clicked() {
            *t = Tune::default();
        }
        ui.separator();
        ui.heading(COLOUR);
        ui.horizontal_wrapped(|ui| {
            for range in Range::ALL {
                // a dot marks the colours that have a change
                let changed = *self.app.grade.colours.of(range) != Adjust::default();
                let label = if changed {
                    format!("{} •", range.name())
                } else {
                    range.name().to_string()
                };
                ui.selectable_value(&mut self.range, range, label);
            }
        });
        let a = self.app.grade.colours.of_mut(self.range);
        slider(ui, "Hue", &mut a.hue);
        slider(ui, "Saturation", &mut a.saturation);
        slider(ui, "Luminance", &mut a.luminance);
        if ui.button(RESET_COLOUR).clicked() {
            self.app.grade.colours = Default::default();
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Size");
            for size in SIZES {
                ui.radio_value(&mut self.app.choice.size, size, format!("{size} points"));
            }
        });
        if ui
            .button(SEND_LUT)
            .on_hover_text("Send this LUT to the editor")
            .clicked()
        {
            self.app.send_to_editor();
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        if let Some(mut choice) = self.app.exporting {
            let mut go = false;
            let mut cancel = false;
            let modal = egui::Modal::new(egui::Id::unique("export")).show(ctx, |ui| {
                ui.heading(EXPORT_LUT);
                export_choice(ui, &mut choice);
                ui.horizontal(|ui| {
                    go = ui.button(EXPORT).clicked();
                    cancel = ui.button(CANCEL).clicked();
                });
            });
            self.app.exporting = Some(choice);
            if go {
                self.app.export_chosen();
            } else if cancel || modal.should_close() {
                self.app.exporting = None;
            }
        }
        if let Some((path, _)) = &self.app.replace {
            let text = format!("{} already exists. Replace it?", path.display());
            let mut answer = None;
            let modal = egui::Modal::new(egui::Id::unique("replace")).show(ctx, |ui| {
                ui.label(text);
                ui.horizontal(|ui| {
                    if ui.button(REPLACE).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(CANCEL).clicked() {
                        answer = Some(false);
                    }
                });
            });
            if let Some(yes) = answer.or_else(|| modal.should_close().then_some(false)) {
                self.app.confirm_replace(yes);
            }
        }
        if self.about {
            let mut close = false;
            let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
                ui.heading("videolore LUT generator");
                ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
                ui.label("Copyright (C) 2026 Andrea Lorenzani. GNU General Public License v3.0.");
                ui.label("The licences of its libraries are in the notices folder.");
                close = ui.button(CLOSE).clicked();
            });
            self.about = !(close || modal.should_close());
        }
    }

    /// One frame of the whole window.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.app.poll();
        if self.app.connected() {
            // a picture may arrive while the window is idle
            ctx.request_repaint_after(crate::app::LOOK_EVERY);
        }
        if let Some(image) = self.app.preview.take() {
            self.texture = Some(ctx.load_texture("preview", image, Default::default()));
        }
        let modal_open = self.app.exporting.is_some() || self.app.replace.is_some() || self.about;
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        if !modal_open && ctx.input_mut(|i| i.consume_shortcut(&undo)) {
            self.app.undo();
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.app.name);
                if self.app.fit.is_some() {
                    ui.label("(change between two pictures)");
                }
                ui.separator();
                ui.label(&self.app.status);
            });
        });
        egui::Panel::right("tools")
            .default_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.tools(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(t) = &self.texture {
                ui.centered_and_justified(|ui| {
                    ui.add(egui::Image::new(t).shrink_to_fit().alt_text("Picture"));
                });
            }
        });
        self.windows(&ctx);
        let held = ctx.input(|i| i.pointer.any_down());
        self.app.settle(held);
    }
}

fn export_choice(ui: &mut egui::Ui, choice: &mut ExportChoice) {
    ui.horizontal(|ui| {
        ui.label("Format");
        for format in Format::ALL {
            ui.radio_value(
                &mut choice.format,
                format,
                format!(".{}", format.extension()),
            );
        }
    });
    ui.horizontal(|ui| {
        ui.label("Points per edge");
        for size in SIZES {
            ui.radio_value(&mut choice.size, size, size.to_string());
        }
    });
}

impl eframe::App for GeneratorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // the worker has no handle on the window: look again soon while it may be busy
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        self.show(ui);
    }
}
