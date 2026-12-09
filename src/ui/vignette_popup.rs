// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The popup of a clip's vignette (4.1.0, REQ-410, REQ-411): Dark edge, Bright centre,
//! Softness and Keep circle, one undo step per change. The circle itself is dragged on the
//! picture ([`super::vignette_box`]).

use super::icons;
use super::strings::tr;
use crate::app::{AppState, Command};
use crate::timeline::ClipId;
use eframe::egui::{self, Ui};

pub const DARK: &str = "Dark edge";
pub const BRIGHT: &str = "Bright centre";
pub const SOFTNESS: &str = "Softness";
pub const KEEP_CIRCLE: &str = "Keep circle";
pub const HINT: &str =
    "Drag the centre of the circle on the picture to move it, a handle to resize it.";

/// A percentage slider; true when the user finished changing it.
fn percent(ui: &mut Ui, label: &str, v: &mut u8) -> bool {
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let r = ui.add(egui::Slider::new(v, 0..=100).suffix(" %"));
        done = r.drag_stopped() || (r.changed() && !r.dragged());
    });
    done
}

/// The body of the vignette popup of `clip`.
pub fn vignette_body(ui: &mut Ui, app: &AppState, clip: ClipId, cmds: &mut Vec<Command>) {
    let Some(stored) = app.project.timeline.get(clip).and_then(|c| c.vignette) else {
        ui.label(tr!(ThisClipHasNoVignette));
        return;
    };
    if let Some(name) = app.clip_name(clip) {
        ui.add(egui::Label::new(format!("Clip: {name}")).truncate());
    }
    ui.weak(HINT);
    // a slider being dragged keeps its value until it is let go
    let id = egui::Id::unique(("videolore-vignette", clip.0));
    let mut v = ui.data(|d| d.get_temp(id)).unwrap_or(stored);
    let mut done = percent(ui, DARK, &mut v.dark);
    done |= percent(ui, BRIGHT, &mut v.bright);
    done |= percent(ui, SOFTNESS, &mut v.softness);
    let mut round = v.keep_circle;
    if ui.checkbox(&mut round, KEEP_CIRCLE).changed() {
        v = v.with_keep_circle(round, app.vignette_frame());
        done = true;
    }
    if done || !ui.input(|i| i.pointer.any_down()) {
        ui.data_mut(|d| d.remove::<crate::vignette::Vignette>(id));
    } else if v != stored {
        ui.data_mut(|d| d.insert_temp(id, v));
    }
    if done && v != stored {
        cmds.push(Command::SetVignette { clip, vignette: v });
    }
    ui.separator();
    super::button(
        ui,
        app,
        &icons::label(icons::TRASH, "Remove effect"),
        Command::RemoveVignette(clip),
        cmds,
    );
}
