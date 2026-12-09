// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The popup of a new text and of an existing text item (REQ-108, REQ-109, REQ-110).
//! A new text is filled in and created by "Add"; an existing one changes as you edit it,
//! one undo step per change.

use super::UiCache;
use super::strings::tr;
use crate::app::{AppState, Command, Popup};
use crate::text::{
    EFFECT_DEFAULT, EFFECT_MAX, EFFECT_MIN, MAX_SIZE_REFUSED, MIN_TTL, Readability, SlideDir,
    TextId, TextItem, parse_max_size, show_max_size,
};
use crate::time::Micros;
use crate::timer::{self, TimerMode, TimerSpec};
use eframe::egui::{self, Ui};

/// The note under the font choice when its font is not installed (REQ-164).
pub const FONT_MISSING: &str = "Font not installed: the bundled font is used";

/// The unit after the Maximum size field.
const PERCENT: &str = "%";

/// The label of the "Add" button.
pub const ADD: &str = "Add";

/// The labels of the timer popup (REQ-407, REQ-408).
pub const NEW_TIMER: &str = "New timer";
pub const SET_TIME: &str = "Set time (mm:ss)";
pub const SET_TIME_REFUSED: &str = "Type minutes and seconds, such as 01:30";
pub const FADE_AT_ZERO: &str = "Fade out at zero";

fn secs(m: Micros) -> f64 {
    m.as_secs_f64()
}

/// A time setting in seconds; true when the user finished changing it.
fn time_value(ui: &mut Ui, v: &mut Micros, min: Micros, max: Micros) -> bool {
    let mut s = secs(*v);
    let r = ui.add(
        egui::DragValue::new(&mut s)
            .range(secs(min)..=secs(max))
            .speed(0.05)
            .max_decimals(2)
            .suffix(" s"),
    );
    *v = Micros::from_secs_f64(s).clamp(min, max);
    r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus())
}

/// One effect row: a checkbox and its setting. Returns true when something was committed.
fn toggle_time(ui: &mut Ui, label: &str, v: &mut Option<Micros>) -> bool {
    let mut on = v.is_some();
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.checkbox(&mut on, label).changed() {
            *v = on.then_some(EFFECT_DEFAULT);
            done = true;
        }
        if let Some(t) = v {
            ui.label(tr!(For));
            done |= time_value(ui, t, EFFECT_MIN, EFFECT_MAX);
        }
    });
    done
}

fn slide_row(ui: &mut Ui, v: &mut Option<(SlideDir, Micros)>) -> bool {
    let mut on = v.is_some();
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.checkbox(&mut on, "Slide in").changed() {
            *v = on.then_some((SlideDir::Left, EFFECT_DEFAULT));
            done = true;
        }
        if let Some((dir, t)) = v {
            egui::ComboBox::from_id_salt("text-slide-dir")
                .selected_text(dir.name())
                .show_ui(ui, |ui| {
                    for d in SlideDir::ALL {
                        done |= ui.selectable_value(dir, d, d.name()).changed();
                    }
                });
            ui.label(tr!(In));
            done |= time_value(ui, t, EFFECT_MIN, EFFECT_MAX);
        }
    });
    done
}

/// The fields common to a new text and an existing one. True when a change is ready to be
/// stored.
fn fields(
    ui: &mut Ui,
    app: &AppState,
    item: &mut TextItem,
    buffer: &mut String,
    max_text: &mut Option<(u64, String)>,
) -> bool {
    let mut done = false;
    ui.label(tr!(TextEnterStartsANew));
    let r = ui.add(
        egui::TextEdit::multiline(buffer)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    item.text = buffer.clone();
    done |= r.lost_focus();
    ui.separator();
    ui.strong(tr!(Effects));
    done |= toggle_time(ui, "Fade IN", &mut item.effects.fade_in);
    done |= toggle_time(ui, "Fade OUT", &mut item.effects.fade_out);
    done |= toggle_time(ui, "Blink every", &mut item.effects.blink);
    done |= slide_row(ui, &mut item.effects.slide);
    ui.separator();
    let max = app.project.timeline.duration().max(MIN_TTL);
    done | look_fields(ui, app, item, max_text, max)
}

/// The time to live (at most `longest`) and the look of a text or timer: colour, font,
/// readability, shadow and maximum size. True when a change is ready to be stored.
fn look_fields(
    ui: &mut Ui,
    app: &AppState,
    item: &mut TextItem,
    max_text: &mut Option<(u64, String)>,
    longest: Micros,
) -> bool {
    let mut done = false;
    // one row: the popup must stay short (REQ-068)
    ui.horizontal(|ui| {
        ui.label(tr!(TimeToLive));
        done |= time_value(ui, &mut item.ttl, MIN_TTL, longest);
        ui.add_space(8.0);
        ui.label(tr!(Colour));
        let before = item.colour;
        let r = egui::color_picker::color_edit_button_srgb(ui, &mut item.colour);
        if item.colour != before && !ui.input(|i| i.pointer.any_down()) {
            done = true;
        }
        done |= r.clicked_elsewhere() && item.colour != before;
    });
    ui.horizontal(|ui| {
        ui.label(tr!(Font));
        let shown = if item.font.is_empty() {
            crate::text::DEFAULT_FONT.to_string()
        } else {
            item.font.clone()
        };
        egui::ComboBox::from_id_salt("text-font")
            .selected_text(shown)
            .width(220.0)
            .show_ui(ui, |ui| match app.fonts.families() {
                None => {
                    ui.label(tr!(LoadingFonts));
                }
                Some(list) => {
                    for f in list {
                        let name = if f == crate::text::DEFAULT_FONT {
                            String::new()
                        } else {
                            f.clone()
                        };
                        if ui.selectable_label(item.font == name, &f).clicked() {
                            item.font = name;
                            done = true;
                        }
                    }
                }
            });
    });
    if !app.fonts.is_installed(&item.font) {
        ui.weak(FONT_MISSING);
    }
    ui.horizontal(|ui| {
        ui.label(tr!(Readability));
        egui::ComboBox::from_id_salt("text-readability")
            .selected_text(item.readability.name())
            .show_ui(ui, |ui| {
                for r in Readability::ALL {
                    done |= ui
                        .selectable_value(&mut item.readability, r, r.name())
                        .changed();
                }
            });
    });
    // the shadow and the maximum size share a row (the popup must stay short, REQ-068)
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!(ShadowLabel));
        let r = ui.add(
            egui::DragValue::new(&mut item.shadow.px)
                .range(0..=crate::base::shadow::SHADOW_MAX)
                .suffix(" px"),
        );
        done |= r.drag_stopped() || (r.changed() && !r.dragged());
        let before = item.shadow.colour;
        let c = egui::color_picker::color_edit_button_srgb(ui, &mut item.shadow.colour);
        done |= item.shadow.colour != before && !ui.input(|i| i.pointer.any_down())
            || c.clicked_elsewhere() && item.shadow.colour != before;
        ui.add_space(8.0);
        done |= max_size_field(ui, item, max_text);
    });
    if let Some((_, text)) = max_text
        && parse_max_size(text).is_err()
    {
        ui.colored_label(ui.visuals().error_fg_color, MAX_SIZE_REFUSED);
    }
    done
}

/// The optional Maximum size of the text (REQ-323): empty is the default cap. A value that
/// is refused shows the message and leaves the stored value as it was.
fn max_size_field(ui: &mut Ui, item: &mut TextItem, typed: &mut Option<(u64, String)>) -> bool {
    let key = item.id.0;
    if typed.as_ref().is_none_or(|(k, _)| *k != key) {
        *typed = Some((key, show_max_size(item.max_size)));
    }
    let Some((_, text)) = typed.as_mut() else {
        return false;
    };
    let mut done = false;
    ui.label(tr!(MaximumSize));
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(48.0)
            .hint_text("10"),
    );
    ui.label(PERCENT);
    if r.lost_focus()
        && let Ok(v) = parse_max_size(text)
        && v != item.max_size
    {
        item.max_size = v;
        done = true;
    }
    // the stored value is shown again when it changed (an undo) and nothing is being typed
    if !r.has_focus() && parse_max_size(text).is_ok_and(|v| v != item.max_size) {
        *text = show_max_size(item.max_size);
    }
    done
}

/// Body of [`Popup::Text`].
pub fn text_body(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    match app.popups.text {
        None if app.popups.new_timer => new_timer(ui, app, cache, cmds),
        None => new_text(ui, app, cache, cmds),
        Some(id) => existing(ui, app, cache, id, cmds),
    }
}

fn new_text(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    let (draft, buffer) = cache.text_draft.get_or_insert_with(|| {
        (
            TextItem::new(TextId(0), String::new(), Micros::ZERO),
            String::new(),
        )
    });
    ui.strong(tr!(NewText));
    ui.weak(format!(
        "It starts at the playhead ({}).",
        crate::time::timecode(app.playhead)
    ));
    fields(ui, app, draft, buffer, &mut cache.max_text);
    ui.separator();
    ui.horizontal(|ui| {
        let cmd = Command::AddText(draft.clone());
        let reason = app.disabled_reason(&cmd);
        let r = ui.add_enabled(reason.is_none(), egui::Button::new(ADD));
        let r = match reason {
            Some(why) => r.on_disabled_hover_text(why),
            None => r,
        };
        if r.clicked() {
            cmds.push(cmd);
            cmds.push(Command::ClosePopup(Popup::Text));
        }
        if ui.button(tr!(Close)).clicked() {
            cmds.push(Command::ClosePopup(Popup::Text));
        }
    });
}

fn existing(ui: &mut Ui, app: &AppState, cache: &mut UiCache, id: TextId, cmds: &mut Vec<Command>) {
    let Some(stored) = app.project.texts.get(id) else {
        ui.label(tr!(ThisTextNoLongerExists));
        return;
    };
    if let Some(pic) = &stored.picture {
        picture_body(ui, app, stored, &pic.name(), cmds);
        return;
    }
    if stored.timer.is_some() {
        existing_timer(ui, app, cache, stored, cmds);
        return;
    }
    ui.strong(tr!(TextWord));
    ui.label(format!(
        "{} – {}",
        crate::time::timecode(stored.start),
        crate::time::timecode(stored.end())
    ));
    let mut item = stored.clone();
    let mut buffer = match &cache.text_edit {
        Some((x, t)) if *x == id => t.clone(),
        _ => stored.text.clone(),
    };
    let done = fields(ui, app, &mut item, &mut buffer, &mut cache.max_text);
    // the text is kept while it is being typed; the stored one shows otherwise
    let typing = ui.memory(|m| m.focused().is_some());
    cache.text_edit = typing.then(|| (id, buffer.clone()));
    if done {
        cmds.push(Command::EditText(item));
    }
    ui.separator();
    let del = Command::DeleteTexts(vec![id]);
    if ui.button(tr!(Delete)).clicked() {
        cmds.push(del);
    }
}

/// The fields of a timer (REQ-407, REQ-408): mode, set time, fade at zero, length and the
/// look. True when a change is ready to be stored.
fn timer_fields(
    ui: &mut Ui,
    app: &AppState,
    item: &mut TextItem,
    typed: &mut Option<(u64, String)>,
    max_text: &mut Option<(u64, String)>,
) -> bool {
    let mut done = false;
    let mut spec = item.timer.unwrap_or_default();
    ui.horizontal(|ui| {
        for mode in TimerMode::ALL {
            done |= ui
                .selectable_value(&mut spec.mode, mode, mode.name())
                .changed();
        }
    });
    if spec.mode == TimerMode::Countdown {
        done |= set_time_field(ui, item.id, &mut spec, typed);
        done |= ui
            .checkbox(&mut spec.fade_out_at_zero, FADE_AT_ZERO)
            .changed();
    }
    item.timer = Some(spec);
    let video = app.project.timeline.duration().max(MIN_TTL);
    done | look_fields(ui, app, item, max_text, video.min(timer::MAX_LEN))
}

/// The time a countdown starts from, typed as `mm:ss`; a value that is refused shows the
/// message and leaves the stored one.
fn set_time_field(
    ui: &mut Ui,
    id: TextId,
    spec: &mut TimerSpec,
    typed: &mut Option<(u64, String)>,
) -> bool {
    if typed.as_ref().is_none_or(|(k, _)| *k != id.0) {
        *typed = Some((id.0, timer::label(u64::from(spec.set_secs))));
    }
    let Some((_, text)) = typed.as_mut() else {
        return false;
    };
    let mut done = false;
    let mut focused = false;
    ui.horizontal(|ui| {
        ui.label(SET_TIME);
        let r = ui.add(egui::TextEdit::singleline(text).desired_width(64.0));
        focused = r.has_focus();
        // a value that can be read counts at once, so that Add takes it too
        if let Some(v) = timer::parse(text)
            && (r.changed() || r.lost_focus())
        {
            spec.set_secs = v;
            done = r.lost_focus();
        }
    });
    if timer::parse(text).is_none() {
        ui.colored_label(ui.visuals().error_fg_color, SET_TIME_REFUSED);
    } else if !focused && timer::parse(text) != Some(spec.set_secs) {
        // the stored value is shown again after an undo
        *text = timer::label(u64::from(spec.set_secs));
    }
    done
}

fn new_timer(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    let draft = cache
        .timer_draft
        .get_or_insert_with(|| TextItem::new_timer(TextId(0), TimerSpec::default(), Micros::ZERO));
    ui.strong(NEW_TIMER);
    ui.weak(format!(
        "It starts at the playhead ({}), centred on the picture.",
        crate::time::timecode(app.playhead)
    ));
    timer_fields(ui, app, draft, &mut cache.timer_time, &mut cache.max_text);
    ui.separator();
    ui.horizontal(|ui| {
        let cmd = Command::AddTimer(draft.clone());
        let reason = app.disabled_reason(&cmd);
        let r = ui.add_enabled(reason.is_none(), egui::Button::new(ADD));
        let r = match reason {
            Some(why) => r.on_disabled_hover_text(why),
            None => r,
        };
        if r.clicked() {
            cmds.push(cmd);
            cmds.push(Command::ClosePopup(Popup::Text));
        }
        if ui.button(tr!(Close)).clicked() {
            cmds.push(Command::ClosePopup(Popup::Text));
        }
    });
}

fn existing_timer(
    ui: &mut Ui,
    app: &AppState,
    cache: &mut UiCache,
    stored: &TextItem,
    cmds: &mut Vec<Command>,
) {
    ui.strong(tr!(Timer));
    ui.label(format!(
        "{} – {}",
        crate::time::timecode(stored.start),
        crate::time::timecode(stored.end())
    ));
    let mut item = stored.clone();
    // the settings changed by a field still being typed are not stored before it is left
    if timer_fields(
        ui,
        app,
        &mut item,
        &mut cache.timer_time,
        &mut cache.max_text,
    ) {
        cmds.push(Command::EditText(item));
    }
    ui.separator();
    if ui.button(tr!(Delete)).clicked() {
        cmds.push(Command::DeleteTexts(vec![stored.id]));
    }
}

/// The popup of a picture item (REQ-287): its file, when it shows, and Delete. Its place and
/// size are set on the picture in the preview, as for a text.
fn picture_body(
    ui: &mut Ui,
    app: &AppState,
    stored: &TextItem,
    name: &str,
    cmds: &mut Vec<Command>,
) {
    ui.strong(format!("Picture {name}"));
    ui.label(format!(
        "{} – {}",
        crate::time::timecode(stored.start),
        crate::time::timecode(stored.end())
    ));
    let mut item = stored.clone();
    ui.horizontal(|ui| {
        ui.label(tr!(TimeToLive));
        let max = app.project.timeline.duration().max(MIN_TTL);
        if time_value(ui, &mut item.ttl, MIN_TTL, max) {
            cmds.push(Command::EditText(item.clone()));
        }
    });
    ui.separator();
    if ui.button(tr!(Delete)).clicked() {
        cmds.push(Command::DeleteTexts(vec![stored.id]));
    }
}
