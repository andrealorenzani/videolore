// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The circle of a vignette on the picture (4.1.0, REQ-410): the centre moves it, the four
//! side handles stretch it into an ellipse (or resize the circle with Keep circle) and the
//! four corner handles resize it keeping its shape. Pure geometry, then the drawing.

use crate::app::{AppState, Command};
use crate::vignette::Vignette;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

/// How close (screen points) the pointer takes a handle.
pub const GRAB: f32 = 9.0;
/// The side of a handle square.
const HANDLE: f32 = 8.0;

/// What of the circle is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    Centre,
    Left,
    Right,
    Top,
    Bottom,
    Corner,
}

/// The centre and radii of `v` on the picture drawn at `picture`, in screen points.
fn on_screen(v: &Vignette, picture: Rect, frame: (u32, u32)) -> (Pos2, f32, f32) {
    let (cx, cy, rx, ry) = v.pixels(frame);
    let k = picture.width() / frame.0.max(1) as f32;
    (
        picture.min + vec2(cx as f32 * k, cy as f32 * k),
        rx as f32 * k,
        ry as f32 * k,
    )
}

/// The handles and where they are.
pub fn handles(v: &Vignette, picture: Rect, frame: (u32, u32)) -> [(Handle, Pos2); 9] {
    let (c, rx, ry) = on_screen(v, picture, frame);
    [
        (Handle::Centre, c),
        (Handle::Left, pos2(c.x - rx, c.y)),
        (Handle::Right, pos2(c.x + rx, c.y)),
        (Handle::Top, pos2(c.x, c.y - ry)),
        (Handle::Bottom, pos2(c.x, c.y + ry)),
        (Handle::Corner, pos2(c.x - rx, c.y - ry)),
        (Handle::Corner, pos2(c.x + rx, c.y - ry)),
        (Handle::Corner, pos2(c.x - rx, c.y + ry)),
        (Handle::Corner, pos2(c.x + rx, c.y + ry)),
    ]
}

/// The handle under `p`, the nearest one.
pub fn hit(v: &Vignette, picture: Rect, frame: (u32, u32), p: Pos2) -> Option<Handle> {
    handles(v, picture, frame)
        .into_iter()
        .map(|(h, at)| (h, at.distance(p)))
        .filter(|(_, d)| *d <= GRAB)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// The vignette after `handle` of `v` was dragged to `p`.
pub fn dragged(v: Vignette, handle: Handle, p: Pos2, picture: Rect, frame: (u32, u32)) -> Vignette {
    let k = f64::from(frame.0.max(1)) / f64::from(picture.width().max(1.0));
    let x = f64::from(p.x - picture.min.x) * k;
    let y = f64::from(p.y - picture.min.y) * k;
    let (cx, cy, rx, ry) = v.pixels(frame);
    let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
    match handle {
        Handle::Centre => {
            let of = |v: f64, side: u32| {
                (v * 1000.0 / f64::from(side.max(1)))
                    .round()
                    .clamp(0.0, 1000.0) as u16
            };
            Vignette {
                cx: of(x, frame.0),
                cy: of(y, frame.1),
                ..v
            }
        }
        Handle::Left | Handle::Right => {
            v.with_radii(dx, if v.keep_circle { dx } else { ry }, frame)
        }
        Handle::Top | Handle::Bottom => {
            v.with_radii(if v.keep_circle { dy } else { rx }, dy, frame)
        }
        Handle::Corner => {
            // the shape is kept: both radii grow by the same factor
            let was = (rx * rx + ry * ry).sqrt().max(1.0);
            let factor = (dx * dx + dy * dy).sqrt() / was;
            v.with_radii(rx * factor, ry * factor, frame)
        }
    }
}

/// The points of the outline of the ellipse.
fn outline(centre: Pos2, rx: f32, ry: f32) -> Vec<Pos2> {
    (0..=96)
        .map(|i| {
            let a = i as f32 / 96.0 * std::f32::consts::TAU;
            centre + vec2(rx * a.cos(), ry * a.sin())
        })
        .collect()
}

/// Draws the circle of the open vignette popup on the picture and follows its handles.
pub fn interact(
    ui: &mut Ui,
    app: &AppState,
    picture: Rect,
    frame: (u32, u32),
    cmds: &mut Vec<Command>,
) {
    let Some((clip, stored)) = app.vignette_handles() else {
        return;
    };
    let id = egui::Id::unique("videolore-vignette-drag");
    let mut held: Option<(Handle, Vignette)> = ui.data(|d| d.get_temp(id));
    let pointer = ui.input(|i| i.pointer.interact_pos());
    // an area of its own over the handles takes the drag before the picture does
    for (n, (_, at)) in handles(&stored, picture, frame).into_iter().enumerate() {
        let r = ui.interact(
            Rect::from_center_size(at, vec2(GRAB * 2.0, GRAB * 2.0)),
            id.with(n),
            Sense::click_and_drag(),
        );
        if r.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(h) = origin.and_then(|p| hit(&stored, picture, frame, p)) {
                held = Some((h, stored));
            }
        }
    }
    let mut shown = stored;
    if let Some((h, _)) = held
        && let Some(p) = pointer
    {
        shown = dragged(stored, h, p, picture, frame);
        held = Some((h, shown));
    }
    if held.is_some() && !ui.input(|i| i.pointer.any_down()) {
        let (_, v) = held.take().unwrap_or((Handle::Centre, stored));
        shown = v;
        if v != stored {
            cmds.push(Command::SetVignette { clip, vignette: v });
        }
    }
    ui.data_mut(|d| match held {
        Some(h) => {
            d.insert_temp(id, h);
        }
        None => d.remove::<(Handle, Vignette)>(id),
    });
    let (c, rx, ry) = on_screen(&shown, picture, frame);
    let painter = ui.painter().with_clip_rect(picture);
    for (width, colour) in [(3.0, Color32::BLACK), (1.5, Color32::WHITE)] {
        painter.add(Shape::line(outline(c, rx, ry), Stroke::new(width, colour)));
    }
    for (_, at) in handles(&shown, picture, frame) {
        let square = Rect::from_center_size(at, vec2(HANDLE, HANDLE));
        painter.rect_filled(square.expand(1.0), 0.0, Color32::BLACK);
        painter.rect_filled(square, 0.0, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: (u32, u32) = (1920, 1080);

    fn picture() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(960.0, 540.0))
    }

    // covers: REQ-410
    #[test]
    fn the_centre_moves_and_the_handles_resize_the_circle_or_stretch_it() {
        let v = Vignette::new(F);
        let r = picture();
        // on a picture drawn at half size: centre (580, 320), radius 216
        assert_eq!(hit(&v, r, F, pos2(580.0, 320.0)), Some(Handle::Centre));
        assert_eq!(hit(&v, r, F, pos2(796.0, 322.0)), Some(Handle::Right));
        assert_eq!(hit(&v, r, F, pos2(580.0, 104.0)), Some(Handle::Top));
        assert_eq!(hit(&v, r, F, pos2(364.0, 104.0)), Some(Handle::Corner));
        assert_eq!(hit(&v, r, F, pos2(450.0, 250.0)), None);
        let moved = dragged(v, Handle::Centre, pos2(100.0, 590.0), r, F);
        assert_eq!((moved.cx, moved.cy), (0, 1000));
        assert_eq!((moved.rx, moved.ry), (v.rx, v.ry));
        // a side handle alone makes an ellipse
        let wide = dragged(v, Handle::Right, pos2(880.0, 320.0), r, F);
        let (_, _, rx, ry) = wide.pixels(F);
        assert!((rx - 600.0).abs() < 2.0 && (ry - 432.0).abs() < 2.0);
        let low = dragged(v, Handle::Bottom, pos2(580.0, 420.0), r, F);
        let (_, _, rx, ry) = low.pixels(F);
        assert!((rx - 432.0).abs() < 2.0 && (ry - 200.0).abs() < 2.0);
        // a corner keeps the shape
        let big = dragged(wide, Handle::Corner, pos2(1180.0, 752.0), r, F);
        let (_, _, rx, ry) = big.pixels(F);
        assert!((rx / ry - 600.0 / 432.0).abs() < 0.02 && rx > 600.0);
        // with Keep circle every handle gives a circle
        let round = v.with_keep_circle(true, F);
        for (h, at) in [
            (Handle::Right, pos2(700.0, 320.0)),
            (Handle::Top, pos2(580.0, 170.0)),
            (Handle::Corner, pos2(800.0, 500.0)),
        ] {
            let (_, _, rx, ry) = dragged(round, h, at, r, F).pixels(F);
            assert!((rx - ry).abs() < 1.0, "{h:?}: {rx} {ry}");
        }
    }
}
