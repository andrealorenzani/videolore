// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The popups of 3.3.0: Reverse bullet time (REQ-378), the type and colour of the fades
//! (REQ-383..385) and the added audio tracks of "Volume and track" (REQ-386).

use super::button;
use crate::added::AddedTrack;
use crate::app::{AppState, Command};
use crate::bullet::{Bullet, Rotation, STEP};
use crate::frame::Rgb;
use crate::time::Micros;
use crate::timeline::{ClipId, FadeSide, NO_DISSOLVE};
use eframe::egui::{self, Button, Id, Ui};

pub const FRAME: &str = "Frame (seconds into the file)";
pub const AT_PLAYHEAD: &str = "At playhead";
pub const INITIAL: &str = "Initial length";
pub const ROTATION: &str = "Rotation";
pub const DURATION: &str = "Rotation duration";
pub const FINAL: &str = "Final length";
pub const APPLY: &str = "Apply";
pub const REMOVE: &str = "Remove";
const GONE: &str = "This clip no longer exists.";
const BULLET_HELP: &str = "The picture slows to a stop on the frame, the camera turns once \
    around it and the time starts again. The sound of the effect is silent.";

pub const TYPE: &str = "Type";
pub const THROUGH_COLOUR: &str = "Fade through colour";
pub const CROSS_DISSOLVE: &str = "Cross dissolve";
const DISSOLVE_HELP: &str = "The two clips overlap by the fade length: the picture blends \
    from one to the other and the sound cross fades. The video gets shorter by that length.";
pub const OUT_COLOUR: &str = "Fade out colour";
pub const IN_COLOUR: &str = "Fade in colour";
pub const VIDEO_COLOUR: &str = "Colour at the ends of the video";

pub const ADD_TRACK: &str = "Add track";
/// Starts the name of each track that can be added.
const ADD: &str = "Add";
pub const OFF: &str = "Off";
pub const MIX: &str = "Mix";
pub const SEPARATE: &str = "Separate track";

/// A length typed in seconds, in whole tenths.
fn tenths(secs: f64) -> Micros {
    Micros((secs * 1_000_000.0 / STEP.0 as f64).round() as i64 * STEP.0)
}

fn seconds_row(ui: &mut Ui, label: &str, value: &mut Micros, range: (f64, f64)) {
    ui.label(label);
    let mut secs = value.as_secs_f64();
    let r = ui.add(
        egui::DragValue::new(&mut secs)
            .range(range.0..=range.1)
            .speed(0.1)
            .max_decimals(1)
            .suffix(" s"),
    );
    if r.changed() {
        *value = tenths(secs);
    }
    ui.end_row();
}

/// The popup of the Reverse bullet time of a clip: the values are edited here and used,
/// as one undo step, by Apply.
pub fn bullet_body(ui: &mut Ui, app: &AppState, clip: ClipId, cmds: &mut Vec<Command>) {
    let tl = &app.project.timeline;
    let (Some(i), Some(start)) = (tl.index_of(clip), app.bullet_default(clip)) else {
        ui.label(GONE);
        return;
    };
    let c = tl.clips[i];
    if !app.is_360_clip(clip) {
        ui.label(crate::app::clip_effects::ONLY_360);
        return;
    }
    // the values being edited start again when the clip's own effect changes (undo, redo)
    let key = Id::unique(("videolore-bullet", clip.0));
    let kept: Option<(Option<Bullet>, Bullet)> = ui.data(|d| d.get_temp(key));
    let mut b = match kept {
        Some((from, b)) if from == c.bullet => b,
        _ => start,
    };
    ui.weak(BULLET_HELP);
    egui::Grid::new("bullet-grid")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(FRAME);
            ui.horizontal(|ui| {
                let mut secs = b.frame.as_secs_f64();
                let range = c.src_in.as_secs_f64()..=c.src_out.as_secs_f64();
                let r = ui.add(
                    egui::DragValue::new(&mut secs)
                        .range(range)
                        .speed(0.05)
                        .max_decimals(3)
                        .suffix(" s"),
                );
                if r.changed() {
                    b.frame = Micros::from_secs_f64(secs);
                }
                let offset = app.playhead - tl.start_of(i);
                let inside = offset >= Micros::ZERO && offset < c.len();
                if ui.add_enabled(inside, Button::new(AT_PLAYHEAD)).clicked() {
                    b.frame = c.src_at(offset);
                }
            });
            ui.end_row();
            seconds_row(ui, INITIAL, &mut b.initial, (0.0, 10.0));
            ui.label(ROTATION);
            ui.horizontal(|ui| {
                for r in Rotation::ALL {
                    ui.radio_value(&mut b.rotation, r, r.name());
                }
            });
            ui.end_row();
            seconds_row(ui, DURATION, &mut b.turn, (0.5, 30.0));
            seconds_row(ui, FINAL, &mut b.last, (0.0, 10.0));
        });
    ui.data_mut(|d| d.insert_temp(key, (c.bullet, b)));
    if let Err(why) = b.check(c.src_in, c.src_out) {
        ui.colored_label(ui.visuals().warn_fg_color, why.to_string());
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(c.bullet != Some(b), Button::new(APPLY))
            .clicked()
        {
            cmds.push(Command::SetBullet {
                clip,
                bullet: Some(b),
            });
        }
        if c.bullet.is_some() {
            button(
                ui,
                app,
                REMOVE,
                Command::SetBullet { clip, bullet: None },
                cmds,
            );
        }
    });
}

/// A colour button; the colour is returned once, when the choosing ends.
fn colour_choice(ui: &mut Ui, salt: (&str, u64), label: &str, current: Rgb) -> Option<Rgb> {
    let key = Id::unique(("videolore-colour", salt.0, salt.1));
    let kept: Option<(Rgb, Rgb)> = ui.data(|d| d.get_temp(key));
    let mut shown = match kept {
        Some((from, c)) if from == current => c,
        _ => current,
    };
    ui.horizontal(|ui| {
        ui.label(label);
        let mut rgb = [shown.0, shown.1, shown.2];
        let r = egui::color_picker::color_edit_button_srgb(ui, &mut rgb);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        shown = Rgb(rgb[0], rgb[1], rgb[2]);
    });
    ui.data_mut(|d| d.insert_temp(key, (current, shown)));
    (shown != current && !ui.input(|i| i.pointer.any_down())).then_some(shown)
}

/// The type of the fade at boundary `b` and its colours (REQ-383..385).
pub fn boundary_choices(ui: &mut Ui, app: &AppState, b: usize, cmds: &mut Vec<Command>) {
    let tl = &app.project.timeline;
    let (Some(l), Some(r)) = (tl.clips.get(b), tl.clips.get(b + 1)) else {
        return;
    };
    let side = tl.fade_side(b);
    let both = side == FadeSide::Both;
    ui.horizontal_wrapped(|ui| {
        ui.label(TYPE);
        if ui.radio(!r.dissolve_in, THROUGH_COLOUR).clicked() && r.dissolve_in {
            cmds.push(Command::SetDissolve {
                left: l.id,
                right: r.id,
                on: false,
            });
        }
        let choice = ui
            .add_enabled(both, egui::RadioButton::new(r.dissolve_in, CROSS_DISSOLVE))
            .on_disabled_hover_text(NO_DISSOLVE);
        if choice.clicked() && !r.dissolve_in {
            cmds.push(Command::SetDissolve {
                left: l.id,
                right: r.id,
                on: true,
            });
        }
    });
    if !both {
        ui.weak(NO_DISSOLVE);
    }
    if r.dissolve_in {
        ui.weak(DISSOLVE_HELP);
        return;
    }
    for (shown, clip, fade_in, label, current) in [
        (
            side != FadeSide::InOnly,
            l.id,
            false,
            OUT_COLOUR,
            l.fade_out_colour,
        ),
        (
            side != FadeSide::OutOnly,
            r.id,
            true,
            IN_COLOUR,
            r.fade_in_colour,
        ),
    ] {
        if shown && let Some(colour) = colour_choice(ui, (label, clip.0), label, current) {
            cmds.push(Command::SetFadeColour {
                clip,
                fade_in,
                colour,
            });
        }
    }
}

/// The colour of the fade at the start or the end of the video.
pub fn edge_colour(ui: &mut Ui, app: &AppState, start: bool, cmds: &mut Vec<Command>) {
    let tl = &app.project.timeline;
    let clip = if start {
        tl.clips.first()
    } else {
        tl.clips.last()
    };
    let Some(c) = clip else { return };
    let (label, current) = if start {
        (IN_COLOUR, c.fade_in_colour)
    } else {
        (OUT_COLOUR, c.fade_out_colour)
    };
    if let Some(colour) = colour_choice(ui, (label, c.id.0), label, current) {
        cmds.push(Command::SetFadeColour {
            clip: c.id,
            fade_in: start,
            colour,
        });
    }
}

/// The colour of the fades at both ends of the video, in the Fades window.
pub fn video_colour(ui: &mut Ui, app: &AppState, cmds: &mut Vec<Command>) {
    let Some(first) = app.project.timeline.clips.first() else {
        return;
    };
    let current = first.fade_in_colour;
    if let Some(colour) = colour_choice(ui, (VIDEO_COLOUR, 0), VIDEO_COLOUR, current) {
        cmds.push(Command::SetVideoFadeColour(colour));
    }
}

/// The "Add track" list of a clip whose file has more than one audio track (REQ-386).
pub fn added_tracks(ui: &mut Ui, app: &AppState, clip: ClipId, cmds: &mut Vec<Command>) {
    let Some(c) = app.project.timeline.get(clip) else {
        return;
    };
    let tracks = app.audio_track_labels(c.media);
    if tracks.len() < 2 {
        return;
    }
    ui.strong(ADD_TRACK);
    for (ordinal, label) in tracks.into_iter().filter(|(o, _)| *o != c.audio_track) {
        let now = c.added_tracks.get(ordinal);
        let mode_name = |t: Option<AddedTrack>| match t {
            None => OFF,
            Some(t) if t.separate => SEPARATE,
            Some(_) => MIX,
        };
        let change = |change: Option<AddedTrack>| Command::SetAddedTrack {
            clip,
            ordinal,
            change,
        };
        let volume = now.map_or(100, |t| t.volume);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{ADD} {label}"));
            egui::ComboBox::from_id_salt(("added-track", ordinal))
                .selected_text(mode_name(now))
                .show_ui(ui, |ui| {
                    for separate in [None, Some(false), Some(true)] {
                        let next = separate.map(|separate| AddedTrack {
                            ordinal,
                            separate,
                            volume,
                        });
                        if ui.selectable_label(now == next, mode_name(next)).clicked() {
                            cmds.push(change(next));
                        }
                    }
                });
            if let Some(t) = now {
                let key = Id::unique(("videolore-added-volume", clip.0, ordinal));
                let mut v: u8 = ui.data(|d| d.get_temp(key)).unwrap_or(t.volume);
                let r = ui.add(egui::Slider::new(&mut v, 0..=100).suffix("%"));
                if r.dragged() {
                    ui.data_mut(|d| d.insert_temp(key, v));
                } else {
                    ui.data_mut(|d| d.remove::<u8>(key));
                    if (r.drag_stopped() || r.changed()) && v != t.volume {
                        cmds.push(change(Some(AddedTrack { volume: v, ..t })));
                    }
                }
            }
        });
    }
}
