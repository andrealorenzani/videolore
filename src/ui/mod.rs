// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The egui user interface. Panels never mutate the state directly: they push
//! [`Command`]s, which are run by [`AppState::dispatch`] at the end of the frame.
//!
//! The window, top to bottom: menu bar ([`menu`]), toolbar ([`toolbar`]), the content area
//! with the four resizable sections ([`layout`]) and the status bar ([`status`]).
//! Floating windows (Settings, effect popups, clip details, shortcuts) are in [`popups`].

pub mod actions;
pub mod applied_effects;
pub mod boxes;
pub mod clip_popups;
pub mod effects;
pub mod export_dialog;
pub mod frame_handles;
pub mod frame_popups;
pub mod icons;
pub mod keymap;
pub mod layout;
pub mod lut_popup;
pub mod markers;
pub mod media;
pub mod menu;
pub mod modals;
pub mod overlap_box;
pub mod overlap_lane;
pub mod picture;
pub mod place;
pub mod placement;
pub mod popups;
pub mod ruler;
pub mod scripts;
pub mod settings;
pub mod splash_ui;
pub mod splash_window;
pub mod status;
pub mod strings;
pub mod text_popup;
pub mod theme;
pub mod timeline;
pub mod toolbar;
pub mod view_menu;
pub mod vignette_box;
pub mod vignette_popup;
pub mod zoom;

use crate::app::{AppState, Command};
use crate::music::Mix;
use crate::settings::interface::Section;
use crate::subtitles::LineId;
use crate::time::{Micros, timecode};
use actions::ActionId;
use eframe::egui::{
    self, Button, Color32, ColorImage, Context, CursorIcon, Id, Pos2, Rect, ScrollArea, Sense,
    Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use strings::tr;

/// A scroll area drawn this frame: its visible part and the whole content (for the
/// "everything reachable" checks).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Container {
    pub viewport: Rect,
    pub content: Rect,
}

/// UI-only state that is not part of the application state.
#[derive(Default)]
pub struct UiCache {
    /// The first sub-row of the overlap lane that is shown (the lane scrolls, ADR-242).
    pub overlap_scroll: usize,
    texture: Option<TextureHandle>,
    serial: u64,
    title: String,
    /// Volumes while a slider is dragged (committed as one undo step on release).
    pub mix_drag: Option<Mix>,
    /// Text of the subtitle line being edited.
    pub line_edit: Option<(LineId, String)>,
    /// The About text (built when the dialog opens).
    pub about: Option<String>,
    /// Section sizes while a border is dragged (saved once, on release).
    pub layout_drag: Option<layout::Fractions>,
    /// Section sizes when the drag started.
    layout_drag_start: Option<layout::Fractions>,
    /// Where the sections were drawn this frame.
    pub sections: Option<layout::SectionRects>,
    /// The saved window place was checked against the screen (REQ-234).
    pub window_checked: bool,
    /// Scroll areas drawn this frame.
    pub containers: Vec<Container>,
    /// Timeline geometry of this frame.
    pub timeline: Option<timeline::Geometry>,
    /// Where the pointer line of the timeline was drawn this frame (REQ-368).
    pub pointer_line: Option<f32>,
    /// The places of the picture strips of this frame: clip, rectangle and snapshot.
    pub strips: Vec<(crate::timeline::ClipId, Rect, crate::strips::Key)>,
    /// The snapshots painted as textures.
    strip_textures: std::collections::HashMap<crate::strips::Key, TextureHandle>,
    /// Where the chooser of overlapping markers opens.
    pub chooser_pos: Option<Pos2>,
    /// The marker a right-click menu is about.
    pub context_marker: Option<markers::Marker>,
    /// The timeline time a right-click menu is about.
    pub context_time: Option<Micros>,
    /// The track picked in the subtitle source dialog.
    pub source_choice: usize,
    /// A clip's volume while its slider is dragged (one undo step on release).
    pub clip_volume_drag: Option<(crate::timeline::ClipId, u8, bool)>,
    /// The subtitle being dragged in the preview: its lines, the pointer offset from the
    /// box centre, the box size (frame pixels).
    pub subtitle_drag: Option<placement::Drag>,
    /// Where a Shift+drag on the timeline started (time) and whether it adds.
    pub range_drag: Option<(Micros, bool)>,
    /// A corner of a box being dragged in the preview.
    pub box_resize: Option<picture::BoxResize>,
    /// A text box being moved or resized in the preview.
    pub text_box_drag: Option<picture::TextBoxDrag>,
    /// The preview picture is being dragged to turn a 360 camera.
    pub camera_drag: bool,
    /// Values of a point of view being edited in its popup: media, its time, and
    /// (time in s, yaw, pitch, zoom in degrees).
    pub pov_edit: Option<(crate::media::MediaId, Micros, [f64; 5])>,
    /// Scale (percent) or Move (x, y percent) typed or dragged in a popup, kept until
    /// the edit ends.
    pub frame_edit: Option<[f64; 2]>,
    /// A Scale corner or Move target being dragged in the preview.
    pub frame_handle: Option<frame_handles::Grab>,
    /// The new text being filled in (its fields and the text buffer).
    pub text_draft: Option<(crate::text::TextItem, String)>,
    /// The timer being filled in, and the set time being typed (REQ-406).
    pub timer_draft: Option<crate::text::TextItem>,
    pub timer_time: Option<(u64, String)>,
    /// The text of an existing item while it is being typed.
    pub text_edit: Option<(crate::text::TextId, String)>,
    /// What is typed in the Maximum size field of the text popup, with the text it is for
    /// (the id of the item, 0 for a new text) (REQ-323).
    pub max_text: Option<(u64, String)>,
    /// The lines that overlap another (REQ-169) with the fingerprint of what they were
    /// computed from: recomputed only when a line, the timeline or the frame changes.
    pub overlaps: Option<(u64, std::collections::BTreeSet<crate::subtitles::LineId>)>,
    /// The last click on the picture that selected a box: where (screen), when and what
    /// (REQ-170: a second click on the same spot selects the next box of the stack).
    pub last_pick: Option<(eframe::egui::Pos2, Instant, boxes::ObjectId)>,
    /// The splash image as textures, loaded when the splash first opens.
    pub splash: Option<splash_window::Loaded>,
    /// Where the splash was drawn this frame.
    pub splash_rects: Option<splash_window::SplashRects>,
    /// The edge of a clip being dragged to trim it, and the time it has moved (REQ-191):
    /// nothing is stored until the release.
    pub edge_drag: Option<timeline::EdgeDrag>,
    /// A subtitle marker or a fade marker being dragged on the timeline (REQ-192, REQ-193).
    pub marker_drag: Option<timeline::MarkerDrag>,
}

impl UiCache {
    pub fn has_texture(&self) -> bool {
        self.texture.is_some()
    }

    /// The subtitle lines whose boxes overlap another line shown at the same time
    /// (REQ-169), kept until the lines, the timeline or the frame change.
    pub fn overlapping_lines(
        &mut self,
        app: &AppState,
    ) -> &std::collections::BTreeSet<crate::subtitles::LineId> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let subs = &app.project.subtitles;
        subs.preset.hash(&mut h);
        for l in &subs.lines {
            (
                l.id,
                l.start,
                l.end,
                &l.text,
                l.position,
                l.size,
                l.anchor.is_some(),
            )
                .hash(&mut h);
        }
        for c in &app.project.timeline.clips {
            (c.media, c.src_in, c.src_out, c.speed).hash(&mut h);
        }
        app.output_size().hash(&mut h);
        let key = h.finish();
        if self.overlaps.as_ref().is_none_or(|(k, _)| *k != key) {
            self.overlaps = Some((key, app.overlapping_lines()));
        }
        &self.overlaps.as_ref().expect("just set").1
    }
}

/// The eframe application.
pub struct VideoloreApp {
    pub state: AppState,
    pub cache: UiCache,
}

impl eframe::App for VideoloreApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        frame_ui(ui, &mut self.state, &mut self.cache, Instant::now());
    }
}

/// True while a dialog covers the window (shortcuts are off).
pub fn modal_open(app: &AppState) -> bool {
    (app.ffmpeg.is_err() && !app.ffmpeg_checking) || app.notice.is_some() || app.modal.is_some()
}

/// Draws one frame into the root `ui` and runs the commands it produced.
pub fn frame_ui(root: &mut Ui, app: &mut AppState, cache: &mut UiCache, now: Instant) {
    let ctx = root.ctx().clone();
    let ctx = &ctx;
    register_subtitle_font(ctx);
    icons::install(ctx);
    theme::apply(ctx, &app.settings.interface);
    keymap::install(ctx, &app.settings.interface.shortcuts);
    app.tick(now);
    // Ctrl/Cmd +, - and 0 zoom the timeline, not the whole interface
    if ctx.options(|o| o.zoom_with_keyboard) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
    }
    update_texture(ctx, app, cache);
    let title = app.title();
    if title != cache.title {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
        cache.title = title;
    }
    cache.containers.clear();

    let mut cmds = Vec::new();
    // the window's size, place and maximised state are remembered (REQ-234); a saved place
    // outside the screen is replaced by the system's (once, at the start)
    ctx.input(|i| {
        let v = i.viewport();
        let saved = app.settings.interface.window;
        if !cache.window_checked
            && let (Some(w), Some(mon)) = (saved, v.monitor_size)
        {
            cache.window_checked = true;
            if w.x.is_some() && w.visible_position((mon.x, mon.y)).is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1280.0, 800.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(40.0, 40.0)));
            }
        }
        let maximised = v.maximized.unwrap_or(false);
        if let Some(w) = place::window_to_save(saved, v.inner_rect, v.outer_rect, maximised) {
            cmds.push(Command::WindowChanged(w));
        }
    });
    let dropped: Vec<PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    });
    if !dropped.is_empty() {
        cmds.push(Command::DropFiles(dropped));
    }
    if !modal_open(app) {
        cmds.extend(keymap::collect(ctx, app));
    }
    // The window's close button: ask first when there are unsaved changes.
    if ctx.input(|i| i.viewport().close_requested()) && !app.close_allowed {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        cmds.push(Command::RequestClose);
    }
    egui::Panel::top("videolore-menubar")
        .resizable(false)
        .show(root, |ui| menu::menu_bar(ui, app, cache, &mut cmds));
    egui::Panel::top("videolore-toolbar")
        .resizable(false)
        .show(root, |ui| toolbar::toolbar(ui, app, &mut cmds));
    egui::Panel::bottom("videolore-statusbar")
        .resizable(false)
        .show(root, |ui| status::status_bar(ui, app, &mut cmds));
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| content(ui, app, cache, &mut cmds));
    popups::windows(ctx, app, cache, &mut cmds);
    settings::banner(ctx, app, &mut cmds);
    modals::modals(ctx, app, cache, &mut cmds);
    drop_hint(ctx);

    for c in cmds {
        if app.is_enabled(&c) {
            let _ = app.dispatch(c, now);
        }
    }
    if let Some(t) = app.clipboard_text.take() {
        ctx.copy_text(t);
    }
    if app.quit_requested {
        app.quit_requested = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    let busy = app.busy() || cache.layout_drag.is_some();
    ctx.request_repaint_after(Duration::from_millis(if busy { 10 } else { 100 }));
}

/// "Drop to import" over the window while files are dragged over it.
fn drop_hint(ctx: &Context) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::unique("videolore-drop"),
    ));
    painter.rect_filled(screen, 0.0, Color32::from_black_alpha(160));
    painter.text(
        screen.center(),
        egui::Align2::CENTER_CENTER,
        "Drop to import (a project is opened)",
        egui::FontId::proportional(22.0),
        Color32::WHITE,
    );
}

fn update_texture(ctx: &Context, app: &AppState, cache: &mut UiCache) {
    let Some(f) = &app.frame else {
        cache.texture = None;
        return;
    };
    if cache.serial == app.frame_serial && cache.texture.is_some() {
        return;
    }
    let size = [f.width as usize, f.height as usize];
    if f.rgba.len() != size[0] * size[1] * 4 {
        return;
    }
    let img = ColorImage::from_rgba_unmultiplied(size, &f.rgba);
    match &mut cache.texture {
        Some(t) => t.set(img, TextureOptions::LINEAR),
        None => cache.texture = Some(ctx.load_texture("preview", img, TextureOptions::LINEAR)),
    }
    cache.serial = app.frame_serial;
}

/// The four sections and the borders between them.
fn content(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    let area = ui.max_rect();
    let f = cache
        .layout_drag
        .unwrap_or(app.settings.layout.unwrap_or_default());
    let arr = layout::Arrangement::of(&app.settings.interface);
    let r = layout::arrange(area, f, layout::MINS, arr);
    cache.sections = Some(r);
    let zoom_range = timeline::zoom_range(app, r.timeline.width());
    let ifc = &app.settings.interface;
    let state = |s: Section| (ifc.is_collapsed(s), s);
    if arr.media != layout::Mode::Hidden {
        section(
            ui,
            cache,
            cmds,
            r.media,
            "Media",
            true,
            state(Section::Media),
            app,
            |_, _| {},
            |ui, _, cmds| media::media_panel(ui, app, cmds),
        );
    }
    section(
        ui,
        cache,
        cmds,
        r.preview,
        "Preview",
        false,
        (false, Section::Preview),
        app,
        |_, _| {},
        |ui, cache, cmds| preview_panel(ui, app, cache, cmds),
    );
    section(
        ui,
        cache,
        cmds,
        r.timeline,
        "Timeline",
        false,
        (false, Section::Timeline),
        app,
        |ui, cmds| timeline::header(ui, app, zoom_range, cmds),
        |ui, cache, cmds| timeline::timeline_panel(ui, app, cache, zoom_range, cmds),
    );
    if arr.effects != layout::Mode::Hidden {
        section(
            ui,
            cache,
            cmds,
            r.effects,
            "Effects",
            true,
            state(Section::Effects),
            app,
            |_, _| {},
            |ui, _, cmds| effects::effects_panel(ui, app, cmds),
        );
    }
    let flipped = [arr.media_right, !arr.effects_left, false];
    for ((s, rect), flip) in r.splitters.into_iter().zip(flipped) {
        // a hidden or collapsed section has no border to drag
        if rect.width() > 0.0 && rect.height() > 0.0 {
            splitter(ui, cache, cmds, area, f, s, rect, flip);
        }
    }
}

/// The menu of a section's header: hide, collapse and dock (REQ-237, REQ-238).
fn section_menu(ui: &mut Ui, app: &AppState, s: Section, cmds: &mut Vec<Command>) {
    let ifc = &app.settings.interface;
    let collapsed = ifc.is_collapsed(s);
    let collapse = if collapsed {
        tr!(Expand)
    } else {
        tr!(Collapse)
    };
    if ui
        .small_button(if collapsed { "+" } else { "–" })
        .on_hover_text(collapse)
        .clicked()
    {
        cmds.push(Command::SetSectionCollapsed(s, !collapsed));
    }
    if s.can_hide() {
        ui.menu_button(tr!(MoreMenu), |ui| {
            if ui.button(tr!(HideSection)).clicked() {
                cmds.push(Command::SetSectionHidden(s, true));
                ui.close();
            }
            let right = s == Section::Media;
            let flipped = ifc.is_flipped(s);
            // Media is at the left and Effects at the right by default
            let to_right = right != flipped;
            let label = if to_right {
                strings::Key::DockLeft
            } else {
                strings::Key::DockRight
            };
            if ui.button(crate::ui::strings::get(label)).clicked() {
                cmds.push(Command::SetSectionFlipped(s, !flipped));
                ui.close();
            }
        });
    }
}

/// A draggable border: resize cursor, live update while dragging, one save on release.
#[allow(clippy::too_many_arguments)]
fn splitter(
    ui: &mut Ui,
    cache: &mut UiCache,
    cmds: &mut Vec<Command>,
    area: Rect,
    f: layout::Fractions,
    s: layout::Splitter,
    rect: Rect,
    flip: bool,
) {
    let resp = ui
        .interact(rect, Id::unique(("videolore-splitter", s)), Sense::drag())
        .on_hover_text(s.tooltip());
    let active = resp.hovered() || resp.dragged();
    if active {
        ui.ctx().set_cursor_icon(if s.is_vertical() {
            CursorIcon::ResizeHorizontal
        } else {
            CursorIcon::ResizeVertical
        });
    }
    let color = if active {
        ui.visuals().selection.bg_fill
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    let line = if s.is_vertical() {
        [rect.center_top(), rect.center_bottom()]
    } else {
        [rect.left_center(), rect.right_center()]
    };
    ui.painter()
        .line_segment(line, Stroke::new(if active { 2.0 } else { 1.0 }, color));
    // measured from where the drag started (per-frame deltas can include the move that
    // came with the press)
    if resp.drag_started() {
        cache.layout_drag_start = Some(f);
    }
    if resp.dragged()
        && let (Some(start), Some(d)) = (cache.layout_drag_start, resp.total_drag_delta())
    {
        let delta = if s.is_vertical() { d.x } else { d.y };
        let delta = if flip { -delta } else { delta };
        cache.layout_drag = Some(layout::drag(start, s, delta, area, layout::MINS));
    }
    if resp.drag_stopped() {
        cache.layout_drag_start = None;
        if let Some(f) = cache.layout_drag.take() {
            cmds.push(Command::SetLayout(f));
        }
    }
}

/// One section: a framed title header (with optional extra controls) and its body, in a
/// scroll area when `scroll` (the timeline and preview handle it themselves).
#[allow(clippy::too_many_arguments)]
fn section(
    ui: &mut Ui,
    cache: &mut UiCache,
    cmds: &mut Vec<Command>,
    rect: Rect,
    title: &str,
    scroll: bool,
    (collapsed, which): (bool, Section),
    app: &AppState,
    header: impl FnOnce(&mut Ui, &mut Vec<Command>),
    body: impl FnOnce(&mut Ui, &mut UiCache, &mut Vec<Command>),
) {
    ui.scope_builder(
        UiBuilder::new().max_rect(rect).id_salt(("section", title)),
        |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            egui::Frame::group(ui.style())
                .inner_margin(4.0)
                .outer_margin(0.0)
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.horizontal(|ui| {
                        ui.strong(title);
                        section_menu(ui, app, which, cmds);
                        if !collapsed {
                            header(ui, cmds);
                        }
                    });
                    if collapsed {
                        return;
                    }
                    ui.separator();
                    if scroll {
                        let area = ScrollArea::both()
                            .id_salt(("section-scroll", title))
                            .auto_shrink(false)
                            // a very low section scrolls inside itself, not past its edge
                            .min_scrolled_height(0.0);
                        scroll_body(ui, cache, area, |ui, cache| body(ui, cache, cmds));
                    } else {
                        body(ui, cache, cmds);
                    }
                });
        },
    );
}

/// Shows `area` and records it in [`UiCache::containers`].
pub fn scroll_body<R>(
    ui: &mut Ui,
    cache: &mut UiCache,
    area: ScrollArea,
    add: impl FnOnce(&mut Ui, &mut UiCache) -> R,
) -> R {
    let out = area.show(ui, |ui| add(ui, cache));
    record(
        cache,
        out.inner_rect,
        out.state.clamped_offset(),
        out.content_size,
    );
    out.inner
}

/// Records a scroll area drawn this frame.
pub fn record(cache: &mut UiCache, viewport: Rect, offset: Vec2, content_size: Vec2) {
    cache.containers.push(Container {
        viewport,
        content: Rect::from_min_size(viewport.min - offset, content_size),
    });
}

/// A button that is greyed out (with the reason in its tooltip) when the command cannot
/// run.
pub fn button(ui: &mut Ui, app: &AppState, label: &str, cmd: Command, cmds: &mut Vec<Command>) {
    let reason = app.disabled_reason(&cmd);
    let mut r = ui.add_enabled(reason.is_none(), Button::new(label));
    if let Some(why) = reason {
        r = r.on_disabled_hover_text(why);
    }
    if r.clicked() {
        cmds.push(cmd);
    }
}

/// Largest rect with the aspect ratio of `size` that fits in `area`, centred.
pub fn fit_rect(area: Rect, size: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 {
        return Rect::from_center_size(area.center(), Vec2::ZERO);
    }
    let s = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * s)
}

/// Height of the preview's two rows of controls.
fn controls_height(ui: &Ui) -> f32 {
    2.0 * ui.spacing().interact_size.y + 3.0 * ui.spacing().item_spacing.y
}

/// The preview: picture, play controls and seek bar. The controls always get their room
/// first; the picture shrinks (to nothing when the section is very small).
fn preview_panel(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    // the picture and its controls on the left, the Applied effects column on the right at the
    // full height of the section (REQ-317); the picture shrinks first (REQ-068)
    let f = cache
        .layout_drag
        .unwrap_or(app.settings.layout.unwrap_or_default());
    let full = ui.available_rect_before_wrap();
    let col_w = layout::applied_width(full.width(), f.applied);
    // two pixels between the picture and the border: a handle on the picture's edge is not
    // taken by the border
    const SEAM: f32 = 2.0;
    let left = Rect::from_min_size(
        full.min,
        vec2(
            (full.width() - col_w - layout::GAP - SEAM).max(0.0),
            full.height(),
        ),
    );
    let border = Rect::from_min_size(
        pos2(left.max.x + SEAM, full.min.y),
        vec2(layout::GAP.min(full.width()), full.height()),
    );
    let right = Rect::from_min_max(pos2(border.max.x.min(full.max.x), full.min.y), full.max);
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        picture_panel(ui, app, cache, cmds);
    });
    applied_border(ui, cache, cmds, f, full.width(), border);
    ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
        applied_effects::show(ui, app, cache, cmds, right.height());
    });
}

/// The border between the picture and the Applied effects column: dragged to the left it
/// widens the column; the share is saved with the layout (REQ-317).
fn applied_border(
    ui: &mut Ui,
    cache: &mut UiCache,
    cmds: &mut Vec<Command>,
    f: layout::Fractions,
    section_w: f32,
    rect: Rect,
) {
    let resp = ui
        .interact(rect, Id::unique("videolore-applied-border"), Sense::drag())
        .on_hover_text(tr!(DragToResizeTheAppliedEffects));
    let active = resp.hovered() || resp.dragged();
    if active {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    let color = if active {
        ui.visuals().selection.bg_fill
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    ui.painter().line_segment(
        [rect.center_top(), rect.center_bottom()],
        Stroke::new(if active { 2.0 } else { 1.0 }, color),
    );
    if resp.drag_started() {
        cache.layout_drag_start = Some(f);
    }
    if resp.dragged()
        && let (Some(start), Some(d)) = (cache.layout_drag_start, resp.total_drag_delta())
    {
        cache.layout_drag = Some(layout::drag_applied(start, section_w, d.x));
    }
    if resp.drag_stopped() {
        cache.layout_drag_start = None;
        if let Some(l) = cache.layout_drag.take() {
            cmds.push(Command::SetLayout(l));
        }
    }
}

/// The picture, the play controls and the seek bar (the left part of the Preview).
fn picture_panel(ui: &mut Ui, app: &AppState, cache: &mut UiCache, cmds: &mut Vec<Command>) {
    let controls_h = controls_height(ui);
    let gap = ui.spacing().item_spacing.y;
    let picture_h = (ui.available_height() - controls_h - gap).max(0.0);
    let area = ScrollArea::vertical()
        .id_salt("preview-scroll")
        .auto_shrink(false);
    scroll_body(ui, cache, area, |ui, cache| {
        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(vec2(w, picture_h), Sense::hover());
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        if let Some(t) = &cache.texture {
            let r = fit_rect(area, t.resolution_vec2());
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(t.id(), r, uv, Color32::WHITE);
            picture::interact(ui, app, cache, cmds, r);
            overlap_box::interact(ui, app, cmds, r);
            // last, so that its handles are taken before the boxes under them
            if let Some(frame) = app.output_size() {
                vignette_box::interact(ui, app, r, frame, cmds);
            }
        }
        if let Some(e) = &app.preview.error {
            ui.painter().text(
                area.left_top() + vec2(4.0, 4.0),
                egui::Align2::LEFT_TOP,
                e,
                egui::FontId::proportional(12.0),
                Color32::LIGHT_RED,
            );
        }
        let dur = app.project.timeline.duration();
        ui.horizontal(|ui| {
            for (label, id) in [
                ("|<", ActionId::GoStart),
                ("<", ActionId::PrevFrame),
                (
                    if app.preview.is_playing() {
                        "Pause"
                    } else {
                        "Play"
                    },
                    ActionId::PlayPause,
                ),
                (">", ActionId::NextFrame),
                (">|", ActionId::GoEnd),
            ] {
                let tip = action_tooltip(ui.ctx(), app, id);
                let cmd = id.command(app);
                let reason = app.disabled_reason(&cmd);
                let r = ui
                    .add_enabled(reason.is_none(), Button::new(label))
                    .on_hover_text(tip)
                    .on_disabled_hover_text(reason.unwrap_or_default());
                if r.clicked() {
                    cmds.push(cmd);
                }
            }
            ui.monospace(format!("{} / {}", timecode(app.playhead), timecode(dur)));
            if app.sphere_at_playhead().is_some() {
                // a 360° clip: save the view shown as a point of view
                let id = ActionId::SetPov;
                let r = ui
                    .button(tr!(SetPOV))
                    .on_hover_text(action_tooltip(ui.ctx(), app, id));
                if r.clicked() {
                    cmds.push(Command::SetPov);
                }
            }
        });
        let mut secs = app.playhead.as_secs_f64();
        let max = dur.as_secs_f64().max(0.001);
        ui.spacing_mut().slider_width = (ui.available_width() - 20.0).max(40.0);
        let r = ui
            .add_enabled(
                dur > Micros::ZERO,
                egui::Slider::new(&mut secs, 0.0..=max).show_value(false),
            )
            .on_hover_text(tr!(SeekDragToMoveThe));
        if r.changed() {
            cmds.push(Command::Seek(Micros::from_secs_f64(secs)));
        }
    });
}

/// The font family the subtitles are measured with (the bundled subtitle font).
pub const SUBTITLE_FAMILY: &str = "videolore-subtitle";

/// Makes the bundled subtitle font available for measuring (once per context).
pub fn register_subtitle_font(ctx: &Context) {
    ctx.add_font(egui::epaint::text::FontInsert::new(
        SUBTITLE_FAMILY,
        egui::FontData::from_static(crate::ass::FONT),
        vec![egui::epaint::text::InsertFontFamily {
            family: egui::FontFamily::Name(SUBTITLE_FAMILY.into()),
            priority: egui::epaint::text::FontPriority::Highest,
        }],
    ));
}

/// The subtitle font at `size`, or the normal one while it is not loaded yet.
pub fn subtitle_font(ctx: &Context, size: f32) -> egui::FontId {
    let family = egui::FontFamily::Name(SUBTITLE_FAMILY.into());
    let loaded = ctx.fonts(|f| f.definitions().families.contains_key(&family));
    egui::FontId::new(
        size.max(1.0),
        if loaded {
            family
        } else {
            egui::FontFamily::Proportional
        },
    )
}

/// Tooltip of an action: what it does and its shortcut ("Save the project (Ctrl+S)").
pub fn action_tooltip(ctx: &Context, app: &AppState, id: actions::ActionId) -> String {
    let tip = id.tooltip(app);
    match keymap::shortcut_text(ctx, id) {
        Some(s) => format!("{tip} ({s})"),
        None => tip,
    }
}

#[cfg(test)]
mod applied_ux_tests;
#[cfg(test)]
mod clarity_ux_tests;
#[cfg(test)]
mod clip_ux_tests;
#[cfg(test)]
mod frame_ux_tests;
#[cfg(test)]
mod gesture_ux_tests;
#[cfg(test)]
mod icon_ux_tests;
#[cfg(test)]
mod interface_ux_tests;
#[cfg(test)]
mod lut_ux_tests;
#[cfg(test)]
mod overlap_ux_tests;
#[cfg(test)]
mod placing_ux_tests;
#[cfg(test)]
mod script_ux_tests;
#[cfg(test)]
mod sphere_ux_tests;
#[cfg(test)]
mod splash_ux_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_ux_tests;
#[cfg(test)]
mod timeline_aids_ux_tests;
#[cfg(test)]
mod ux_tests;
#[cfg(test)]
mod v31_ux_tests;
