// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;

// covers: REQ-380, REQ-382
#[test]
fn a_turn_adds_to_the_view_and_wraps() {
    let base = Camera::new(17_000, 3_000, 9000);
    let side = base.turned_around(9_000, 0);
    assert_eq!((side.yaw_cd, side.pitch_cd), (-10_000, 3_000));
    let over = base.turned_around(0, 9_000);
    assert_eq!(
        (over.yaw_cd, over.pitch_cd),
        (17_000, 12_000),
        "over the top"
    );
    assert_eq!(base.turned_around(0, 18_000).pitch_cd, -15_000);
    assert_eq!(base.turned_around(36_000, 36_000), base);
    let f = sphere_filter("bt0", over, 640, 320);
    assert!(
        f.starts_with("v360@bt0=input=e:output=e:reset_rot=1:w=640:h=320:"),
        "{f}"
    );
    assert!(f.contains("pitch=120.00"), "{f}");
}

// covers: REQ-380
#[test]
fn turn_commands_update_every_frame_of_the_turn_and_both_edges() {
    let fps = Fps { num: 30, den: 1 };
    let s = |v: f64| Micros::from_secs_f64(v);
    let turn = (s(1.0), s(2.0));
    let cam = |t: Micros| {
        if t > turn.0 && t < turn.1 {
            Camera::FRONT.turned_around(((t - turn.0).0 / 100) as i32, 0)
        } else {
            Camera::FRONT
        }
    };
    let clock = TurnClock {
        fps,
        len: s(3.0),
        turn,
        max_per_second: 10,
        offset: s(0.5),
    };
    let text = command_lines_turn("v360@c0", cam, &clock, (640, 360));
    assert_eq!(
        text.lines().count(),
        30,
        "29 turned frames and the one back"
    );
    assert!(
        text.lines().next().unwrap().starts_with("1.516"),
        "offset: {text}"
    );
    assert!(text.lines().last().unwrap().contains("yaw 0.00"));
    // a very fast frame rate is capped during the turn
    let clock = TurnClock {
        fps: Fps { num: 120, den: 1 },
        ..clock
    };
    let capped = command_lines_turn("v360@c0", cam, &clock, (640, 360));
    assert!(capped.lines().count() <= 62, "{}", capped.lines().count());
}

// covers: REQ-112
#[test]
fn a_point_straight_ahead_is_at_the_centre_and_the_projection_inverts() {
    let cam = Camera::new(3000, 1000, 9000);
    let (x, y) = project(cam, 1600, 900, 30.0, 10.0).unwrap();
    assert!(
        (x - 800.0).abs() < 1e-6 && (y - 450.0).abs() < 1e-6,
        "{x} {y}"
    );
    // 45 degrees to the right on the horizon of a 90 degrees camera: the right edge
    let (x, y) = project(Camera::FRONT, 1600, 900, 45.0, 0.0).unwrap();
    assert!((x - 1600.0).abs() < 1e-6 && (y - 450.0).abs() < 1e-6);
    // up is up, left is left
    let (_, y) = project(Camera::FRONT, 1600, 900, 0.0, 10.0).unwrap();
    assert!(y < 450.0);
    let (x, _) = project(Camera::FRONT, 1600, 900, -20.0, 0.0).unwrap();
    assert!(x < 800.0);
    // behind the camera
    assert!(project(Camera::FRONT, 1600, 900, 180.0, 0.0).is_none());
    assert!(project(Camera::FRONT, 1600, 900, 90.0, 0.0).is_none());
    // inverse
    for (yaw, pitch, px, py) in [(10.0, 5.0, 100.0, 80.0), (-170.0, -30.0, 1500.0, 800.0)] {
        let cam = Camera::new((yaw * 100.0) as i64, (pitch * 100.0) as i64, 7000);
        let (a, b) = unproject(cam, 1600, 900, px, py);
        let (qx, qy) = project(cam, 1600, 900, a, b).unwrap();
        assert!(
            (qx - px).abs() < 1e-6 && (qy - py).abs() < 1e-6,
            "{qx} {qy}"
        );
    }
    let (yaw, pitch) = unproject(Camera::new(-18000, 0, 9000), 1600, 900, 800.0, 450.0);
    assert_eq!((yaw.round(), pitch.round()), (180.0, 0.0));
}

// covers: REQ-112
#[test]
fn a_fixed_point_moves_left_when_the_camera_turns_right_and_returns() {
    let (w, h) = (1600, 900);
    let at = Camera::new(3000, 1000, 9000);
    // the item added with the view at yaw 30, pitch 10
    let (yaw, pitch) = (30.0, 10.0);
    // after the camera turned 40 degrees to the right it is on the left of the centre,
    // 40 degrees away measured on the horizontal plane (the angle seen from the centre)
    let turned = Camera::new(7000, 1000, 9000);
    let (x, y) = project(turned, w, h, yaw, pitch).unwrap();
    assert!(x < 800.0);
    let (back_yaw, back_pitch) = unproject(turned, w, h, x, y);
    assert!((back_yaw - yaw).abs() < 0.01 && (back_pitch - pitch).abs() < 0.01);
    let c = unproject(turned, w, h, 800.0, 450.0);
    assert!((c.0 - 70.0).abs() < 0.01);
    assert!(
        ((yaw - c.0).abs() - 40.0).abs() <= 1.0,
        "{} deg apart",
        (yaw - c.0).abs()
    );
    // turning back puts it where it was
    let (x0, y0) = project(at, w, h, yaw, pitch).unwrap();
    assert!((x0 - 800.0).abs() < 1e-6 && (y0 - 450.0).abs() < 1e-6);
    // zooming in makes it farther from the centre (bigger, like the scene)
    let zoomed = Camera::new(7000, 1000, 5000);
    let (xz, _) = project(zoomed, w, h, yaw, pitch).unwrap();
    assert!(xz < x);
}

// covers: REQ-112
#[test]
fn the_anchor_of_a_new_item_is_the_view_centre_with_the_size_of_the_view() {
    let a = anchor_at(Camera::new(3000, 1000, 9000), 1600, 900);
    assert_eq!((a.yaw_cd, a.pitch_cd), (3000, 1000));
    // 90 degrees wide: 60% = 54 degrees wrap; the view is about 58.7 degrees high: 5%
    assert_eq!(a.width_cd, 5400);
    assert!((a.height_cd as i64 - 293).abs() <= 2, "{}", a.height_cd);
    assert!(a.is_valid());
}
fn pov(t_s: i64, yaw: i32) -> Pov {
    Pov::new(
        Micros(t_s * 1_000_000),
        Camera::new(yaw as i64 * 100, 0, 9000),
    )
}

// covers: REQ-102
#[test]
fn midpoint_is_45_degrees() {
    let p = [pov(0, 0), pov(10, 90)];
    let c = at(&p, Micros(5_000_000)).unwrap();
    assert!((c.yaw_deg() - 45.0).abs() < 0.01);
}

// covers: REQ-102
#[test]
fn holds_before_and_after_and_single_pov() {
    let p = [pov(2, 30), pov(4, 60)];
    assert_eq!(at(&p, Micros(0)).unwrap().yaw_cd, 3000);
    assert_eq!(at(&p, Micros(9_000_000)).unwrap().yaw_cd, 6000);
    let one = [pov(3, -20)];
    assert_eq!(at(&one, Micros(0)).unwrap().yaw_cd, -2000);
    assert_eq!(at(&one, Micros(8_000_000)).unwrap().yaw_cd, -2000);
    assert_eq!(at(&[], Micros(0)), None);
}

// covers: REQ-102
#[test]
fn yaw_takes_the_short_way_round() {
    let p = [pov(0, 170), pov(10, -170)];
    let mid = at(&p, Micros(5_000_000)).unwrap();
    assert_eq!(mid.yaw_cd, 18000);
    let q = [pov(0, -10), pov(10, 10)];
    assert_eq!(at(&q, Micros(5_000_000)).unwrap().yaw_cd, 0);
    let r = [pov(0, 0), pov(10, 180)];
    assert!(at(&r, Micros(2_500_000)).unwrap().yaw_cd > 0);
}

#[test]
fn pitch_and_zoom_interpolate_directly() {
    let a = Camera::new(0, -3000, 4000);
    let b = Camera::new(0, 3000, 10000);
    let m = a.lerp(b, 0.5);
    assert_eq!((m.pitch_cd, m.fov_cd), (0, 7000));
}

#[test]
fn clamps_and_wraps() {
    let c = Camera::new(36100, 12000, 100);
    assert_eq!((c.yaw_cd, c.pitch_cd, c.fov_cd), (100, 9000, 3000));
    assert_eq!(Camera::new(-18000, -20000, 99999).yaw_cd, 18000);
    assert_eq!(Camera::new(0, 0, 99999).fov_cd, 11000);
    assert!(Camera::FRONT.is_in_range());
    assert!(
        !Camera {
            yaw_cd: 40000,
            ..Camera::FRONT
        }
        .is_in_range()
    );
    assert_eq!(Camera::default(), Camera::FRONT);
}

// covers: REQ-101
#[test]
fn drag_of_100_pixels_is_the_same_angle_everywhere() {
    let c = Camera::FRONT;
    // 90 degrees over 900 pixels: 100 px = 10 degrees, picture follows the pointer
    let d = c.dragged(100.0, 0.0, 900.0);
    assert_eq!(d.yaw_cd, -1000);
    let e = c.dragged(0.0, 100.0, 900.0);
    assert_eq!(e.pitch_cd, 1000);
    assert_eq!(c.dragged(f32::NAN, 0.0, 900.0), c);
    assert_eq!(c.dragged(1.0, 0.0, 0.0), c);
}

// covers: REQ-101
#[test]
fn pitch_stops_at_the_poles_and_zoom_stays_in_range() {
    let c = Camera::FRONT.dragged(0.0, 100_000.0, 900.0);
    assert_eq!(c.pitch_cd, 9000);
    let c = Camera::FRONT.dragged(0.0, -100_000.0, 900.0);
    assert_eq!(c.pitch_cd, -9000);
    assert_eq!(Camera::FRONT.zoomed(100_000.0).fov_cd, 3000);
    assert_eq!(Camera::FRONT.zoomed(-100_000.0).fov_cd, 11000);
    assert!(Camera::FRONT.zoomed(100.0).fov_cd < 9000);
    assert_eq!(Camera::FRONT.zoomed(f32::INFINITY), Camera::FRONT);
    // free turn around
    let w = Camera::FRONT.dragged(-100_000.0, 0.0, 900.0);
    assert!(w.yaw_cd > -18000 && w.yaw_cd <= 18000);
}

#[test]
fn set_replace_remove_and_limit() {
    let mut p = CameraPaths::default();
    let m = MediaId(1);
    assert!(p.is_empty());
    p.set(m, pov(5, 10)).unwrap();
    p.set(m, pov(1, 20)).unwrap();
    p.set(m, pov(5, 30)).unwrap();
    assert_eq!(p.path(m).len(), 2);
    assert_eq!(p.path(m)[0].t, Micros(1_000_000));
    assert_eq!(p.path(m)[1].cam.yaw_cd, 3000);
    assert_eq!(
        p.set(
            m,
            Pov {
                t: Micros(-1),
                cam: Camera::FRONT,
                ease: Default::default(),
            }
        ),
        Err(PovError::BadTime)
    );
    assert!(p.remove(m, Micros(1_000_000)));
    assert!(!p.remove(m, Micros(1_000_000)));
    assert!(!p.remove(MediaId(9), Micros(0)));
    p.edit(m, Micros(5_000_000), pov(2, 1)).unwrap();
    assert_eq!(p.path(m)[0].t, Micros(2_000_000));
    assert_eq!(p.edit(m, Micros(7), pov(2, 1)), Err(PovError::BadTime));
    assert_eq!(p.media_ids().count(), 1);
    p.drop_media(m);
    assert!(p.is_empty());
    for i in 0..MAX_POVS as i64 {
        p.set(
            m,
            Pov {
                t: Micros(i),
                cam: Camera::FRONT,
                ease: Default::default(),
            },
        )
        .unwrap();
    }
    assert_eq!(
        p.set(
            m,
            Pov {
                t: Micros(100_000),
                cam: Camera::FRONT,
                ease: Default::default(),
            }
        ),
        Err(PovError::TooMany)
    );
    // replacing at the limit still works
    p.set(
        m,
        Pov {
            t: Micros(3),
            cam: Camera::new(5, 0, 9000),
            ease: Default::default(),
        },
    )
    .unwrap();
}

#[test]
fn validation_refuses_structure_and_fixes_views() {
    let dur = |m: MediaId| (m.0 == 1).then_some(Micros(10_000_000));
    let ok = |p: &mut CameraPaths| p.validate(dur);
    let mut p = CameraPaths::default();
    p.map.insert(
        MediaId(1),
        vec![
            Pov {
                t: Micros(2),
                cam: Camera {
                    yaw_cd: 99999,
                    pitch_cd: 99999,
                    fov_cd: 1,
                    roll_cd: 0,
                },
                ease: Default::default(),
            },
            Pov {
                t: Micros(1),
                cam: Camera::FRONT,
                ease: Default::default(),
            },
        ],
    );
    ok(&mut p).unwrap();
    let v = p.path(MediaId(1));
    assert_eq!(v[0].t, Micros(1));
    assert!(v[1].cam.is_in_range());
    let mut q = CameraPaths::default();
    q.map.insert(MediaId(2), vec![pov(1, 1)]);
    assert!(ok(&mut q).is_err());
    let mut q = CameraPaths::default();
    q.map.insert(MediaId(1), vec![pov(11, 1)]);
    assert!(ok(&mut q).is_err());
    let mut q = CameraPaths::default();
    q.map.insert(MediaId(1), vec![pov(1, 1), pov(1, 2)]);
    assert!(ok(&mut q).is_err());
    let mut q = CameraPaths::default();
    q.map.insert(
        MediaId(1),
        (0..201)
            .map(|i| Pov {
                t: Micros(i),
                cam: Camera::FRONT,
                ease: Default::default(),
            })
            .collect(),
    );
    assert!(ok(&mut q).is_err());
}

#[test]
fn json_round_trip_and_duplicates() {
    let mut p = CameraPaths::default();
    p.set(MediaId(3), pov(1, 5)).unwrap();
    let j = serde_json::to_string(&p).unwrap();
    let q: CameraPaths = serde_json::from_str(&j).unwrap();
    assert_eq!(p, q);
    let dup = r#"[{"media":1,"povs":[]},{"media":1,"povs":[]}]"#;
    assert!(serde_json::from_str::<CameraPaths>(dup).is_err());
    assert!(serde_json::from_str::<CameraPaths>("{\"a\":1}").is_err());
    assert!(serde_json::from_str::<CameraPaths>("[{\"media\":1,\"povs\":[{\"t\":1.5}]}]").is_err());
}

#[test]
fn field_of_view_maths() {
    let v = vertical_fov_deg(90.0, 1920, 1080);
    assert!((v - 58.7155).abs() < 0.01);
    let d = diagonal_fov_deg(90.0, 1920, 1080);
    assert!((d - 97.8508).abs() < 0.01);
    assert!(diagonal_fov_deg(110.0, 100, 10_000) <= 170.0);
}

#[test]
fn filter_text_is_numbers_only() {
    let f = filter("c0", Camera::new(1000, -500, 9000), 1920, 1080);
    assert_eq!(
        f,
        "v360@c0=input=e:output=flat:reset_rot=1:w=1920:h=1080:d_fov=97.8508:yaw=10.00:pitch=-5.00:interp=linear"
    );
}

// covers: REQ-102
#[test]
fn command_lines_only_while_the_camera_moves() {
    let fps = Fps::new(10, 1).unwrap();
    let p = [pov(0, 0), pov(1, 10), pov(5, 10)];
    let s = command_lines(
        "v360@c0",
        &p,
        Micros::ZERO,
        Micros(2_000_000),
        fps,
        1920,
        1080,
    );
    let lines: Vec<&str> = s.lines().collect();
    // frames 1..=9 move, frame 10 onwards holds
    assert_eq!(lines.len(), 10);
    assert_eq!(lines[0], "0.050000-0.150000 v360@c0 yaw 1.00;");
    assert!(lines[9].starts_with("0.950000-1.050000 v360@c0 yaw 10.00"));
    // a still camera or one POV gives nothing
    assert_eq!(
        command_lines(
            "v360@c0",
            &p[..1],
            Micros::ZERO,
            Micros(2_000_000),
            fps,
            1920,
            1080
        ),
        ""
    );
    assert_eq!(
        command_lines(
            "v360@c0",
            &p,
            Micros(2_000_000),
            Micros(4_000_000),
            fps,
            1920,
            1080
        ),
        ""
    );
    assert_eq!(
        command_lines("v360@c0", &p, Micros(5), Micros(5), fps, 1, 1),
        ""
    );
}

#[test]
fn command_lines_carry_changed_values_and_use_segment_time() {
    let fps = Fps::new(10, 1).unwrap();
    let a = Pov {
        t: Micros::ZERO,
        cam: Camera::new(0, 0, 9000),
        ease: Default::default(),
    };
    let b = Pov {
        t: Micros(1_000_000),
        cam: Camera::new(0, 1000, 5000),
        ease: Default::default(),
    };
    let s = command_lines(
        "v360@c0",
        &[a, b],
        Micros::ZERO,
        Micros(1_000_000),
        fps,
        1920,
        1080,
    );
    let first = s.lines().next().unwrap();
    assert!(first.contains("v360@c0 pitch ") && first.contains("v360@c0 d_fov "));
    assert!(!first.contains("yaw"));
    // starting inside the path: times restart at the segment start
    let s2 = command_lines(
        "v360@c0",
        &[a, b],
        Micros(500_000),
        Micros(1_000_000),
        fps,
        1920,
        1080,
    );
    assert!(s2.starts_with("0.050000-0.150000 "));
}

#[test]
fn long_paths_get_a_coarser_step() {
    let fps = Fps::new(30, 1).unwrap();
    let p = [pov(0, 0), pov(40_000_000, 90)];
    // 40e6 s is far beyond the cap: step > 1 keeps the file bounded
    let s = command_lines(
        "v360@c0",
        &p,
        Micros::ZERO,
        Micros(40_000_000 * 1_000_000 / 40),
        fps,
        1920,
        1080,
    );
    assert!(s.lines().count() as i64 <= MAX_COMMAND_LINES);
}

// covers: REQ-271
#[test]
fn an_eased_segment_is_slow_at_the_ends_and_exact_at_both_of_them() {
    let mut a = pov(0, 0);
    a.ease = Ease::EaseInOut;
    let b = pov(4, 90);
    let path = [a, b];
    let yaw = |t: i64| at(&path, Micros(t)).unwrap().yaw_deg();
    assert_eq!(yaw(0), 0.0);
    assert_eq!(yaw(4_000_000), 90.0);
    assert!((yaw(2_000_000) - 45.0).abs() < 0.01, "the middle");
    // a quarter of the time: smoothstep(0.25) = 0.15625 of the way, behind the straight 22.5
    assert!(
        (yaw(1_000_000) - 14.0625).abs() < 0.01,
        "{}",
        yaw(1_000_000)
    );
    assert!((yaw(3_000_000) - 75.9375).abs() < 0.01);
    // straight stays straight, and the choice is of the segment that starts at the POV
    let straight = [pov(0, 0), b];
    assert!((at(&straight, Micros(1_000_000)).unwrap().yaw_deg() - 22.5).abs() < 0.01);
    assert_eq!(Ease::Straight.apply(0.3), 0.3);
    assert_eq!(Ease::EaseInOut.apply(-1.0), 0.0);
    assert_eq!(Ease::EaseInOut.apply(2.0), 1.0);
}

// covers: REQ-270
#[test]
fn roll_turns_the_picture_and_is_written_only_when_there_is_one() {
    let c = Camera::FRONT.with_roll(3000);
    assert_eq!(c.roll_deg(), 30.0);
    assert_eq!(Camera::FRONT.with_roll(99_999).roll_cd, MAX_ROLL_CD);
    assert_eq!(Camera::FRONT.with_roll(-99_999).roll_cd, -MAX_ROLL_CD);
    // dragging and zooming keep the roll; Shift and drag across the picture is a quarter turn
    assert_eq!(c.dragged(10.0, 5.0, 800.0).roll_cd, 3000);
    assert_eq!(c.zoomed(40.0).roll_cd, 3000);
    assert_eq!(Camera::FRONT.rolled(200.0, 800.0).roll_cd, 2250);
    assert_eq!(Camera::FRONT.rolled(f32::NAN, 800.0), Camera::FRONT);
    // roll goes along a segment like the other values
    let mid = Camera::FRONT.lerp(c, 0.5);
    assert_eq!(mid.roll_cd, 1500);
    // the filter names the roll only when it is not 0
    assert!(!filter("c0", Camera::FRONT, 640, 360).contains("roll"));
    assert!(filter("c0", c, 640, 360).contains(":roll=30.00:"));
    // a path with roll 30 at 5 s: the commands carry it
    let path = [
        Pov::new(Micros(0), Camera::FRONT),
        Pov::new(Micros(5_000_000), c),
    ];
    let lines = command_lines(
        "v360@c0",
        &path,
        Micros(0),
        Micros(5_000_000),
        Fps::new(10, 1).unwrap(),
        640,
        360,
    );
    assert!(lines.contains("v360@c0 roll 29.40"), "{lines}");
    assert!(!lines.contains("yaw"));
    // Reset view: roll 0 again (the camera of a reset is the front view)
    assert_eq!(Camera::FRONT.roll_cd, 0);
    // a project without roll or ease is written as before and one with them is read back
    let plain = serde_json::to_string(&Pov::new(Micros(1), Camera::FRONT)).unwrap();
    assert!(
        !plain.contains("roll") && !plain.contains("ease"),
        "{plain}"
    );
    let rolled = Pov {
        ease: Ease::EaseInOut,
        ..Pov::new(Micros(1), c)
    };
    let back: Pov = serde_json::from_str(&serde_json::to_string(&rolled).unwrap()).unwrap();
    assert_eq!(back, rolled);
    let old: Pov = serde_json::from_str(&plain).unwrap();
    assert_eq!((old.cam.roll_cd, old.ease), (0, Ease::Straight));
}

// covers: REQ-266
#[test]
fn an_export_updates_the_camera_at_most_ten_times_a_second() {
    let path = [
        Pov::new(Micros(0), Camera::new(-17000, 0, 9000)),
        Pov::new(Micros(10_000_000), Camera::new(17000, 2000, 9000)),
    ];
    let fps = Fps::new(30, 1).unwrap();
    let all = command_lines(
        "v360@c0",
        &path,
        Micros(0),
        Micros(10_000_000),
        fps,
        1920,
        1080,
    );
    let capped = command_lines_capped(
        "v360@c0",
        &path,
        Micros(0),
        Micros(10_000_000),
        fps,
        (1920, 1080),
        EXPORT_UPDATES_PER_SECOND,
    );
    assert!(all.lines().count() > 250, "{}", all.lines().count());
    assert!(capped.lines().count() <= 100, "{}", capped.lines().count());
    assert!(
        capped.lines().count() >= 90,
        "the camera still moves smoothly enough"
    );
    // 0 means every frame, and a slow frame rate is not slowed further
    let same = command_lines_capped(
        "v360@c0",
        &path,
        Micros(0),
        Micros(10_000_000),
        fps,
        (1920, 1080),
        0,
    );
    assert_eq!(same, all);
    let slow = command_lines_capped(
        "v360@c0",
        &path,
        Micros(0),
        Micros(10_000_000),
        Fps::new(5, 1).unwrap(),
        (1920, 1080),
        10,
    );
    assert!(slow.lines().count() <= 50);
}
