// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The window of videolore player (egui). Panels never change the state directly: they
//! push commands, which run at the end of the frame. Every button and menu item has an
//! icon beside its text (REQ-142).

use crate::app::{Command, PlayerState, SKIP};
use crate::fullscreen::HINT_TEXT;
use crate::screenshot;
use eframe::egui::{
    self, Align2, Button, Color32, ColorImage, Context, CursorIcon, Event, Id, Key, Modifiers,
    Order, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use videolore::media::display_name;
use videolore::time::{Micros, timecode};
use videolore::ui::icons;
use videolore::ui::placement;

/// The eframe application.
pub struct PlayerApp {
    pub state: PlayerState,
    pub cache: PlayerCache,
}

impl eframe::App for PlayerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        frame_ui(ui, &mut self.state, &mut self.cache, Instant::now());
    }
}

/// A capture of the window asked for.
struct Capture {
    /// Where the picture was in the captured frame.
    picture: Rect,
    /// Where the window puts the capture.
    image: Arc<Mutex<Option<Arc<ColorImage>>>>,
    /// Frames waited so far.
    waited: u32,
}

/// UI-only state.
#[derive(Default)]
pub struct PlayerCache {
    texture: Option<TextureHandle>,
    serial: u64,
    title: String,
    /// Full screen as last sent to the window.
    fullscreen_sent: bool,
    /// A line is being dragged.
    line_drag: Option<placement::Drag>,
    /// The picture is being dragged to turn a 360 video.
    camera_drag: bool,
    /// Where the picture was drawn this frame (screen pixels).
    pub picture: Option<Rect>,
    /// The About text (built when the dialog opens).
    about: Option<String>,
    /// The start screen's textures, loaded when it first opens.
    splash: Option<videolore::ui::splash_window::Loaded>,
    /// Where the start screen was drawn this frame (screen pixels).
    pub splash_rects: Option<videolore::ui::splash_window::SplashRects>,
    /// A capture was asked for.
    shot: Option<Capture>,
}

/// The icon of an item of the player.
pub mod icon {
    use videolore::ui::icons as i;
    pub const OPEN: &str = i::FOLDER_OPEN;
    pub const QUIT: &str = i::SIGN_OUT;
    pub const FULLSCREEN: &str = i::CORNERS_OUT;
    pub const AUDIO: &str = i::SPEAKER_HIGH;
    pub const SUBTITLES: &str = i::SUBTITLES;
    pub const NO_SUBTITLES: &str = i::X;
    pub const OPEN_SRT: &str = i::FILE_VIDEO;
    pub const ABOUT: &str = i::INFO;
    pub const PLAY: &str = i::PLAY;
    pub const PAUSE: &str = i::PAUSE;
    pub const STOP: &str = i::STOP;
    pub const VOLUME: &str = i::SPEAKER_HIGH;
    pub const MUTED: &str = i::SPEAKER_SLASH;
    pub const SKIP_BACK: &str = i::SKIP_BACK;
    pub const OK: &str = i::CHECK;
    pub const NEXT: &str = i::SKIP_FORWARD;
    pub const PLAYLIST: &str = i::LIST;
    pub const FOLDER: &str = i::FILM_STRIP;
    pub const EDITOR: &str = i::MONITOR_PLAY;
    pub const SCREENSHOT: &str = i::IMAGE;
    pub const UP: &str = i::CARET_UP;
    pub const DOWN: &str = i::CARET_DOWN;
    pub const REMOVE: &str = i::TRASH;
}

fn label(icon: &str, text: &str) -> String {
    icons::label(icon, text)
}

/// Draws one frame and runs the commands it produced.
pub fn frame_ui(root: &mut Ui, app: &mut PlayerState, cache: &mut PlayerCache, now: Instant) {
    let ctx = root.ctx().clone();
    let ctx = &ctx;
    videolore::ui::register_subtitle_font(ctx);
    icons::install(ctx);
    app.tick(now);
    update_texture(ctx, app, cache);
    let title = app.title();
    if title != cache.title {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
        cache.title = title;
    }
    if app.fullscreen.on != cache.fullscreen_sent {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.fullscreen.on));
        cache.fullscreen_sent = app.fullscreen.on;
    }
    let mut cmds = Vec::new();
    let moved = ctx.input(|i| {
        i.pointer.delta() != egui::Vec2::ZERO
            || i.events
                .iter()
                .any(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. }))
    });
    if moved {
        app.fullscreen.pointer_moved(now);
    }
    let dropped: Vec<PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    });
    if let Some(p) = dropped.into_iter().next() {
        cmds.push(Command::Open(p));
    }
    let modal = app.notice.is_some() || app.show_about;
    cmds.extend(captured(ctx, app, cache));
    cmds.extend(keys(ctx, app, modal));

    if !app.fullscreen.on {
        egui::Panel::top("player-menubar")
            .resizable(false)
            .show(root, |ui| menu_bar(ui, app, &mut cmds));
        egui::Panel::bottom("player-controls")
            .resizable(false)
            .show(root, |ui| {
                controls(ui, app, &mut cmds);
                if !app.status.is_empty() {
                    ui.weak(&app.status);
                }
            });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| picture(ui, app, cache, &mut cmds, now));
    popups(ctx, app, cache, &mut cmds);
    // the capture is of this frame: its picture is drawn without anything over it
    if app.shooting && cache.shot.is_none() {
        match cache.picture {
            Some(picture) => {
                let image = Arc::new(Mutex::new(None));
                let (slot, window) = (Arc::clone(&image), ctx.clone());
                ctx.request_screenshot(move |taken| {
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(taken);
                    window.request_repaint();
                });
                cache.shot = Some(Capture {
                    picture,
                    image,
                    waited: 0,
                });
            }
            None => cmds.push(Command::ScreenshotFailed),
        }
    }

    for c in cmds {
        app.dispatch(c, now);
    }
    if app.quit {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    ctx.request_repaint_after(Duration::from_millis(if app.busy() { 10 } else { 100 }));
}

/// Frames a capture is waited for.
const SHOT_PATIENCE: u32 = 200;

/// The capture asked for, once the window gives it: the picture cut out of it.
fn captured(ctx: &Context, app: &PlayerState, cache: &mut PlayerCache) -> Option<Command> {
    if !app.shooting {
        cache.shot = None;
        return None;
    }
    let capture = cache.shot.as_mut()?;
    let image = capture
        .image
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    match image {
        Some(image) => Some(
            match screenshot::crop(&image, capture.picture, ctx.pixels_per_point()) {
                Some(shot) => Command::SaveScreenshot(shot),
                None => Command::ScreenshotFailed,
            },
        ),
        None => {
            capture.waited += 1;
            (capture.waited > SHOT_PATIENCE).then_some(Command::ScreenshotFailed)
        }
    }
}

/// Keyboard shortcuts of this frame. Esc closes the start screen, then a dialog, then the full-screen popup,
/// then leaves full screen.
fn keys(ctx: &Context, _app: &PlayerState, modal: bool) -> Vec<Command> {
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        let mut take = |m: Modifiers, k: Key| i.consume_key(m, k);
        if take(Modifiers::NONE, Key::Escape) {
            out.push(Command::Escape);
        }
        if modal {
            return;
        }
        if take(Modifiers::NONE, Key::Space) {
            out.push(Command::PlayPause);
        }
        if take(Modifiers::NONE, Key::F11) || take(Modifiers::NONE, Key::F) {
            out.push(Command::ToggleFullScreen);
        }
        if take(Modifiers::COMMAND, Key::O) {
            out.push(Command::PickOpen);
        }
        if take(Modifiers::COMMAND, Key::Q) {
            out.push(Command::Quit);
        }
        if take(Modifiers::NONE, Key::M) {
            out.push(Command::ToggleMute);
        }
        if take(Modifiers::NONE, Key::ArrowLeft) {
            out.push(Command::Skip(Micros(-SKIP.0)));
        }
        if take(Modifiers::NONE, Key::ArrowRight) {
            out.push(Command::Skip(SKIP));
        }
    });
    out
}

fn menu_bar(ui: &mut Ui, app: &PlayerState, cmds: &mut Vec<Command>) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui
                .add(
                    Button::new(label(icon::OPEN, "Open…")).shortcut_text(
                        ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
                            Modifiers::COMMAND,
                            Key::O,
                        )),
                    ),
                )
                .clicked()
            {
                cmds.push(Command::PickOpen);
                ui.close();
            }
            let has = app.has_media();
            for (icon, text, tip, cmd, on) in [
                (
                    icon::PLAYLIST,
                    "Add to playlist…",
                    "Add videos to play after the others",
                    Command::AddToPlaylist,
                    true,
                ),
                (
                    icon::FOLDER,
                    "Open folder…",
                    "Play the videos of a folder, in name order",
                    Command::OpenFolder,
                    true,
                ),
                (
                    icon::EDITOR,
                    "Open in editor",
                    "Edit this video in videolore",
                    Command::OpenInEditor,
                    has,
                ),
            ] {
                if ui
                    .add_enabled(on, Button::new(label(icon, text)))
                    .on_hover_text(tip)
                    .clicked()
                {
                    cmds.push(cmd);
                    ui.close();
                }
            }
            // an audio file has no picture to take (REQ-412)
            if app.sound.is_none()
                && ui
                    .add_enabled(
                        app.has_video(),
                        Button::new(label(icon::SCREENSHOT, "Take screenshot")),
                    )
                    .on_hover_text("Save the picture on the screen as a PNG file")
                    .clicked()
            {
                cmds.push(Command::TakeScreenshot);
                ui.close();
            }
            ui.separator();
            if ui.button(label(icon::QUIT, "Quit")).clicked() {
                cmds.push(Command::Quit);
                ui.close();
            }
        });
        ui.menu_button("View", |ui| {
            let r = ui
                .add_enabled(
                    true,
                    Button::new(label(icon::FULLSCREEN, "Full screen")).shortcut_text("F11"),
                )
                .on_hover_text("Show only the picture and its controls");
            if r.clicked() {
                cmds.push(Command::ToggleFullScreen);
                ui.close();
            }
        });
        ui.menu_button("Playlist", |ui| playlist_menu(ui, app, cmds));
        if app.sound.is_none() {
            ui.menu_button("Audio", |ui| audio_menu(ui, app, cmds));
            ui.menu_button("Subtitles", |ui| subtitles_menu(ui, app, cmds));
        }
        ui.menu_button("Help", |ui| {
            if ui
                .button(label(icon::ABOUT, "About videolore player"))
                .clicked()
            {
                cmds.push(Command::ShowAbout);
                ui.close();
            }
        });
    });
}

/// The videos of the list in their order, the playing one marked, each with Move up,
/// Move down and Remove (REQ-374). Only the rows in view are drawn.
fn playlist_menu(ui: &mut Ui, app: &PlayerState, cmds: &mut Vec<Command>) {
    let items = &app.playlist.items;
    if items.is_empty() {
        ui.add_enabled(
            false,
            Button::new(label(icon::PLAYLIST, "The playlist is empty")),
        );
        return;
    }
    ui.set_min_width(420.0);
    let row = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show_rows(ui, row, items.len(), |ui, range| {
            for i in range {
                let Some(p) = items.get(i) else { break };
                ui.horizontal(|ui| {
                    let mut change = |ui: &mut Ui, on: bool, text: String, cmd: Command| {
                        if ui.add_enabled(on, Button::new(text)).clicked() {
                            cmds.push(cmd);
                        }
                    };
                    change(ui, i > 0, label(icon::UP, "Move up"), Command::MoveUp(i));
                    change(
                        ui,
                        i + 1 < items.len(),
                        label(icon::DOWN, "Move down"),
                        Command::MoveDown(i),
                    );
                    change(
                        ui,
                        true,
                        label(icon::REMOVE, "Remove"),
                        Command::RemoveFromPlaylist(i),
                    );
                    let name = format!("{}. {}", i + 1, display_name(p));
                    let name = if app.playlist.current == Some(i) {
                        egui::RichText::new(name).strong()
                    } else {
                        egui::RichText::new(name)
                    };
                    ui.add(egui::Label::new(name).truncate());
                });
            }
        });
}

/// The audio tracks of the video, the playing one marked (REQ-338).
fn audio_menu(ui: &mut Ui, app: &PlayerState, cmds: &mut Vec<Command>) {
    let tracks = app.audio_tracks();
    if tracks.is_empty() {
        ui.add_enabled(false, Button::new(label(icon::MUTED, "No audio track")));
        return;
    }
    for (ordinal, name) in tracks {
        let b = Button::selectable(app.audio_track() == ordinal, label(icon::AUDIO, &name));
        if ui.add(b).clicked() {
            cmds.push(Command::ChooseAudio(ordinal));
            ui.close();
        }
    }
}

fn subtitles_menu(ui: &mut Ui, app: &PlayerState, cmds: &mut Vec<Command>) {
    let video = app.has_video();
    let none = Button::selectable(
        app.subs.selected.is_none(),
        label(icon::NO_SUBTITLES, "None"),
    );
    if ui.add_enabled(video, none).clicked() {
        cmds.push(Command::ChooseSubtitles(None));
        ui.close();
    }
    for (i, s) in app.subs.sources.iter().enumerate() {
        let b = Button::selectable(
            app.subs.selected == Some(i),
            label(icon::SUBTITLES, &s.menu_name()),
        );
        if ui.add(b).clicked() {
            cmds.push(Command::ChooseSubtitles(Some(i)));
            ui.close();
        }
    }
    ui.separator();
    let open = ui
        .add_enabled(video, Button::new(label(icon::OPEN_SRT, "Open .srt…")))
        .on_hover_text("Choose a subtitle file for this video")
        .on_disabled_hover_text("Open a video first");
    if open.clicked() {
        cmds.push(Command::PickSrt);
        ui.close();
    }
}

/// The playback controls: play/pause, time, seek bar, mute and volume.
fn controls(ui: &mut Ui, app: &PlayerState, cmds: &mut Vec<Command>) {
    let has = app.has_media();
    ui.horizontal(|ui| {
        let (icon, text) = if app.is_playing() {
            (icon::PAUSE, "Pause")
        } else {
            (icon::PLAY, "Play")
        };
        if ui
            .add_enabled(has, Button::new(label(icon, text)))
            .on_hover_text("Play or pause (Space)")
            .clicked()
        {
            cmds.push(Command::PlayPause);
        }
        if app.sound.is_some()
            && ui
                .button(label(icon::STOP, "Stop"))
                .on_hover_text("Stop and go back to the start")
                .clicked()
        {
            cmds.push(Command::Stop);
        }
        if ui
            .add_enabled(has, Button::new(label(icon::SKIP_BACK, "Start")))
            .on_hover_text("Back to the start")
            .clicked()
        {
            cmds.push(Command::Seek(Micros::ZERO));
        }
        // the playlist (REQ-254): shown when there is more than one video in it
        if app.playlist.items.len() > 1 {
            if ui
                .add_enabled(
                    app.playlist.previous().is_some(),
                    Button::new(label(icon::SKIP_BACK, "Previous")),
                )
                .on_hover_text("The previous video of the playlist")
                .clicked()
            {
                cmds.push(Command::Previous);
            }
            if ui
                .add_enabled(
                    app.playlist.next().is_some(),
                    Button::new(label(icon::NEXT, "Next")),
                )
                .on_hover_text("The next video of the playlist")
                .clicked()
            {
                cmds.push(Command::Next);
            }
        }
        ui.monospace(time_text(app));
        let (vol_icon, vol_tip) = if app.muted() {
            (icon::MUTED, "Sound is off: click to turn it on (M)")
        } else {
            (icon::VOLUME, "Click to turn the sound off (M)")
        };
        // the right end: volume, then mute
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut v = f32::from(app.volume());
            if ui
                .add_enabled(
                    has,
                    egui::Slider::new(&mut v, 0.0..=100.0)
                        .show_value(false)
                        .step_by(1.0),
                )
                .on_hover_text("Volume")
                .changed()
            {
                cmds.push(Command::SetVolume(v.round() as u8));
            }
            if ui
                .add_enabled(has, Button::new(label(vol_icon, "Sound")))
                .on_hover_text(vol_tip)
                .clicked()
            {
                cmds.push(Command::ToggleMute);
            }
        });
    });
    let dur = app.duration().as_secs_f64().max(0.001);
    let mut secs = app.playhead.as_secs_f64();
    ui.spacing_mut().slider_width = (ui.available_width() - 20.0).max(40.0);
    let r = ui
        .add_enabled(
            has,
            egui::Slider::new(&mut secs, 0.0..=dur).show_value(false),
        )
        .on_hover_text("Seek: drag to move");
    if r.changed() {
        cmds.push(Command::Seek(Micros::from_secs_f64(secs)));
    }
}

/// The time of the video and its length, then the length of a list of two or more videos
/// in brackets (REQ-375).
pub fn time_text(app: &PlayerState) -> String {
    let own = format!("{} / {}", timecode(app.playhead), timecode(app.duration()));
    match app.playlist.total() {
        Some(total) => format!("{own} [{}]", total_text(total)),
        None => own,
    }
}

/// `hh:mm:ss` of a list's length; dashes while it is not known.
pub fn total_text(total: Option<Micros>) -> String {
    match total {
        Some(t) => {
            let s = t.0.max(0) / 1_000_000;
            format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
        }
        None => "--:--:--".into(),
    }
}

fn update_texture(ctx: &Context, app: &PlayerState, cache: &mut PlayerCache) {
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
        None => cache.texture = Some(ctx.load_texture("player", img, TextureOptions::LINEAR)),
    }
    cache.serial = app.frame_serial;
}

/// The picture, its drags and (in full screen) the floating controls.
fn picture(
    ui: &mut Ui,
    app: &PlayerState,
    cache: &mut PlayerCache,
    cmds: &mut Vec<Command>,
    now: Instant,
) {
    let area = ui.max_rect();
    ui.painter().rect_filled(area, 0.0, Color32::BLACK);
    cache.picture = None;
    if app.sound.is_some() {
        histogram(ui, area, &app.bars);
    } else if let Some(t) = &cache.texture {
        let r = videolore::ui::fit_rect(area, t.resolution_vec2());
        ui.painter().image(
            t.id(),
            r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        cache.picture = Some(r);
        if !app.shooting {
            interact(ui, app, cache, cmds, r);
        }
    } else if !app.has_video() {
        let text = if app.opening() {
            &app.status
        } else {
            "Open a video with File > Open…, or drop a file here"
        };
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(16.0),
            Color32::GRAY,
        );
    }
    if let Some(e) = app.preview.error.as_ref().filter(|_| !app.shooting) {
        ui.painter().text(
            area.left_top() + vec2(6.0, 6.0),
            Align2::LEFT_TOP,
            e,
            egui::FontId::proportional(13.0),
            Color32::LIGHT_RED,
        );
    }
    if app.fullscreen.on && app.fullscreen.controls_visible(now) && !app.shooting {
        egui::Area::new(Id::unique("player-fs-controls"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -8.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width((area.width() - 80.0).clamp(300.0, 900.0));
                    controls(ui, app, cmds);
                });
            });
    }
}

/// The rectangle of each bar of the histogram in `area`, from the lowest band on the left.
pub fn bar_rects(area: Rect, bars: &[f32]) -> Vec<Rect> {
    let inner = area.shrink2(vec2(area.width() * 0.05, area.height() * 0.15));
    let step = inner.width() / bars.len().max(1) as f32;
    bars.iter()
        .enumerate()
        .map(|(i, v)| {
            let left = inner.left() + step * i as f32;
            Rect::from_min_max(
                pos2(left, inner.bottom() - inner.height() * v.clamp(0.0, 1.0)),
                pos2(left + step * 0.8, inner.bottom()),
            )
        })
        .collect()
}

/// The live histogram of an audio file (REQ-413).
fn histogram(ui: &Ui, area: Rect, bars: &[f32]) {
    for r in bar_rects(area, bars) {
        ui.painter()
            .rect_filled(r, 1.0, Color32::from_rgb(90, 170, 255));
    }
}

/// Dragging on the picture: a subtitle line moves; on a 360 video anything else turns the
/// camera (the same gesture, limits and code as the editor's); the wheel zooms.
fn interact(
    ui: &mut Ui,
    app: &PlayerState,
    cache: &mut PlayerCache,
    cmds: &mut Vec<Command>,
    pic: Rect,
) {
    let Some(frame) = app.output_size() else {
        return;
    };
    let resp = ui.interact(pic, Id::unique("player-picture"), Sense::click_and_drag());
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let boxes = line_boxes(&ctx, app);
    let to_frame = |p| placement::to_frame(p, pic, frame);
    if resp.drag_started() {
        let origin = ui
            .input(|i| i.pointer.press_origin())
            .or(resp.interact_pointer_pos());
        cache.line_drag = None;
        cache.camera_drag = false;
        if let Some(o) = origin {
            let f = to_frame(o);
            match placement::hit(&boxes, f) {
                Some((id, r)) => {
                    cache.line_drag = Some(placement::Drag {
                        line: id,
                        ids: vec![id],
                        texts: Vec::new(),
                        grab: f - r.center(),
                        size: r.size(),
                        frame,
                        // a 360 view keeps the whole box on the picture
                        whole_box: app.is_360(),
                    });
                }
                None => cache.camera_drag = app.is_360(),
            }
        }
    }
    if let Some(d) = cache.line_drag.clone() {
        if let Some(p) = resp.interact_pointer_pos() {
            let pos = placement::drag_to(&d, to_frame(p));
            if resp.drag_stopped() {
                cmds.push(Command::DragLines(None));
                cmds.push(Command::PlaceLines { ids: d.ids, pos });
            } else {
                cmds.push(Command::DragLines(Some((d.ids, pos))));
            }
        }
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        if resp.drag_stopped() {
            cache.line_drag = None;
        }
    } else if cache.camera_drag {
        let d = resp.drag_delta();
        if d != egui::Vec2::ZERO {
            cmds.push(Command::DragCamera {
                dx: d.x,
                dy: d.y,
                view_w: pic.width(),
            });
        }
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        if resp.drag_stopped() {
            cache.camera_drag = false;
        }
    } else if resp.hovered() {
        match resp
            .hover_pos()
            .map(|p| placement::hit(&boxes, to_frame(p)))
        {
            Some(Some(_)) => ctx.set_cursor_icon(CursorIcon::Grab),
            _ if app.is_360() => ctx.set_cursor_icon(CursorIcon::Grab),
            _ => {}
        }
    }
    if app.is_360() && resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            cmds.push(Command::ZoomCamera(scroll));
        }
    }
    if resp.clicked() {
        cmds.push(Command::PlayPause);
    }
    if resp.double_clicked() {
        cmds.push(Command::ToggleFullScreen);
    }
    // the lines that can be dragged show a thin outline while the pointer is over the picture
    if resp.hovered() || cache.line_drag.is_some() {
        for (_, r) in &boxes {
            painter.rect_stroke(
                placement::to_screen(*r, pic, frame),
                2.0,
                egui::Stroke::new(1.0, Color32::from_white_alpha(120)),
                egui::StrokeKind::Outside,
            );
        }
    }
}

/// The boxes of the lines on screen now (frame pixels), measured with the subtitle font.
pub fn line_boxes(ctx: &Context, app: &PlayerState) -> Vec<(videolore::subtitles::LineId, Rect)> {
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Background, Id::NULL));
    let mut measure = |t: &str, size: f32, wrap: f32| {
        painter
            .layout(
                t.to_string(),
                videolore::ui::subtitle_font(ctx, size),
                Color32::WHITE,
                wrap,
            )
            .size()
    };
    app.line_boxes(&mut measure)
}

/// The start screen, the full-screen hint, the notice and About.
fn popups(ctx: &Context, app: &PlayerState, cache: &mut PlayerCache, cmds: &mut Vec<Command>) {
    if app.splash {
        let (outcome, rects) =
            videolore::ui::splash_window::show(ctx, &mut cache.splash, &videolore::splash::PLAYER);
        cache.splash_rects = rects;
        if outcome == videolore::ui::splash_window::SplashOutcome::Close {
            cmds.push(Command::CloseSplash);
        }
    } else {
        cache.splash_rects = None;
    }
    if app.fullscreen.hint_visible() && !app.shooting {
        egui::Window::new("player-fs-hint")
            .title_bar(false)
            .order(Order::Foreground)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 40.0))
            .show(ctx, |ui| {
                ui.label(label(icon::FULLSCREEN, HINT_TEXT));
                if ui.button(label(icon::OK, "OK")).clicked() {
                    cmds.push(Command::DismissFullScreenHint);
                }
            });
    }
    if let Some(n) = &app.notice {
        egui::Modal::new(Id::unique("player-notice")).show(ctx, |ui| {
            ui.heading(label(icons::INFO, "videolore player"));
            ui.label(n);
            if ui.button(label(icon::OK, "OK")).clicked() {
                cmds.push(Command::DismissNotice);
            }
        });
    }
    if app.show_about {
        let text = cache
            .about
            .get_or_insert_with(|| videolore::notices::about_text_player(app.ffmpeg.as_ref().ok()));
        let mut open = true;
        egui::Window::new(label(icon::ABOUT, "About videolore player"))
            .open(&mut open)
            .default_width(560.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(text.as_str()).monospace()).wrap(),
                        );
                    });
            });
        if !open {
            cmds.push(Command::CloseAbout);
        }
    } else {
        cache.about = None;
    }
}
