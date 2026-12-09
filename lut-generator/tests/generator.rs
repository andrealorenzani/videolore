// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The LUT generator without a display: its state with fake file dialogs, and its window
//! drawn into an off-screen egui context.

use eframe::egui;
use image::{Rgb, RgbImage};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use videolore::grade::{Grade, Range};
use videolore::handoff::{Kind, Link, Message, Program, inbox, message};
use videolore::lut::parse_by_extension;
use videolore::lut::write::Format;
use videolore_lut_generator::app::{
    App, Dialogs, ExportChoice, FROM_EDITOR, LOOK_EVERY, MAX_UNDO, SAMPLE_NAME, SENT,
};
use videolore_lut_generator::{export, picture_io, ui};

#[derive(Default)]
struct Script {
    open: VecDeque<Option<PathBuf>>,
    save: VecDeque<Option<PathBuf>>,
    titles: Vec<String>,
}

struct Fake(Rc<RefCell<Script>>);

impl Dialogs for Fake {
    fn open_picture(&mut self, title: &str) -> Option<PathBuf> {
        let mut s = self.0.borrow_mut();
        s.titles.push(title.to_string());
        s.open.pop_front().flatten()
    }
    fn save_lut(&mut self, _format: Format) -> Option<PathBuf> {
        self.0.borrow_mut().save.pop_front().flatten()
    }
}

fn idle(app: &mut App) {
    assert!(
        app.wait_idle(Duration::from_secs(120)),
        "the work did not end"
    );
}

fn start() -> (App, Rc<RefCell<Script>>) {
    let script = Rc::new(RefCell::new(Script::default()));
    let mut app = App::new(Box::new(Fake(script.clone())));
    idle(&mut app);
    (app, script)
}

fn picture(path: &Path, w: u32, h: u32, add: u8) -> PathBuf {
    RgbImage::from_fn(w, h, |x, y| {
        Rgb([x, y, x + y].map(|v| (v * 5 % 200) as u8 + add))
    })
    .save(path)
    .unwrap();
    path.to_path_buf()
}

// covers: REQ-393
#[test]
fn the_sample_is_shown_first_and_an_imported_image_takes_its_place() {
    let (mut app, script) = start();
    assert_eq!(app.name, SAMPLE_NAME);
    assert_eq!(app.picture.full.dimensions(), (1206, 1305));
    assert_eq!(app.picture.preview.height(), picture_io::PREVIEW_SIDE);
    let first = app.preview.take().expect("a preview");
    assert_eq!(first.resolution()[1], 1024);

    let d = tempfile::tempdir().unwrap();
    let own = picture(&d.path().join("own.png"), 40, 30, 0);
    script.borrow_mut().open.push_back(Some(own));
    app.import_image();
    idle(&mut app);
    assert_eq!(app.name, "own.png");
    assert_eq!(app.preview.take().unwrap().resolution(), [40, 30]);
    // a cancelled dialog changes nothing
    app.import_image();
    app.import_pair();
    idle(&mut app);
    assert_eq!(app.name, "own.png");
}

// covers: REQ-396
#[test]
fn every_change_redraws_and_is_one_undo_step() {
    let (mut app, _) = start();
    assert!(!app.can_undo());
    let before = app.preview.take().unwrap();
    // a slider drag: several values while held, one step when released
    for v in [10.0, 30.0, 60.0] {
        app.grade.tune.brightness = v;
        app.settle(true);
    }
    assert!(!app.can_undo());
    idle(&mut app);
    assert_ne!(app.preview.take().unwrap(), before, "drawn while held");
    app.settle(false);
    app.grade.colours.of_mut(Range::Red).hue = 40.0;
    app.settle(false);
    app.undo();
    assert_eq!(app.grade.tune.brightness, 60.0);
    assert_eq!(app.grade.colours, Default::default());
    app.undo();
    assert_eq!(app.grade, Grade::default());
    assert!(!app.can_undo());
    app.undo();
    idle(&mut app);
    assert_eq!(app.preview.take().unwrap(), before);
    for i in 0..MAX_UNDO + 5 {
        app.grade.tune.contrast = (i % 2) as f32 + 1.0;
        app.settle(false);
    }
    let mut steps = 0;
    while app.can_undo() {
        app.undo();
        steps += 1;
    }
    assert_eq!(steps, MAX_UNDO);
}

// covers: REQ-396
#[test]
fn the_same_settings_give_the_same_table() {
    let mut g = Grade::default();
    g.tune.ambience = 35.0;
    assert_eq!(export::table(&g, None, 17), export::table(&g, None, 17));
}

// covers: REQ-397
#[test]
fn a_pair_of_pictures_gives_their_change_and_sizes_must_match() {
    let (mut app, script) = start();
    let d = tempfile::tempdir().unwrap();
    let original = picture(&d.path().join("original.png"), 64, 48, 0);
    let brighter = picture(&d.path().join("brighter.png"), 64, 48, 20);
    let small = picture(&d.path().join("small.png"), 32, 48, 0);

    let pick = |second: &PathBuf| {
        let mut s = script.borrow_mut();
        s.open.push_back(Some(original.clone()));
        s.open.push_back(Some(second.clone()));
    };
    pick(&small);
    app.import_pair();
    idle(&mut app);
    assert!(
        app.status.contains("64 x 48") && app.status.contains("32 x 48"),
        "{}",
        app.status
    );
    assert_eq!(app.name, SAMPLE_NAME, "nothing changed");
    assert!(app.fit.is_none());

    pick(&brighter);
    app.import_pair();
    idle(&mut app);
    assert_eq!(app.name, "original.png and brighter.png");
    let table = export::table(&app.grade, app.fit.as_deref(), 33);
    let original = picture_io::load(&d.path().join("original.png")).unwrap();
    for p in original.pixels() {
        let out = table.sample(p.0.map(|v| f32::from(v) / 255.0));
        for k in 0..3 {
            let want = f32::from(p.0[k]) + 20.0;
            assert!((out[k] * 255.0 - want).abs() <= 2.0, "{:?} {out:?}", p.0);
        }
    }
    // one picture again: the pair's change is dropped
    script.borrow_mut().open.push_back(Some(small));
    app.import_image();
    idle(&mut app);
    assert!(app.fit.is_none());
    // only the first picture chosen
    script
        .borrow_mut()
        .open
        .push_back(Some(d.path().join("original.png")));
    app.import_pair();
    idle(&mut app);
    assert_eq!(app.name, "small.png");
}

// covers: REQ-399
#[test]
fn png_and_jpeg_open_and_anything_else_is_refused_by_name() {
    let (mut app, script) = start();
    let d = tempfile::tempdir().unwrap();
    let jpeg = d.path().join("photo.jpg");
    picture(&d.path().join("p.png"), 16, 8, 0);
    let image = image::open(d.path().join("p.png")).unwrap();
    image.save(&jpeg).unwrap();
    assert_eq!(picture_io::load(&jpeg).unwrap().dimensions(), (16, 8));

    std::fs::write(d.path().join("text.png"), "not a picture").unwrap();
    std::fs::write(
        d.path().join("anim.gif"),
        b"GIF89a\x01\x00\x01\x00\x00\x00\x00;",
    )
    .unwrap();
    let mut cut = std::fs::read(d.path().join("p.png")).unwrap();
    cut.truncate(40);
    std::fs::write(d.path().join("cut.png"), cut).unwrap();
    // a header that promises more than 16 megapixels is refused before decoding
    RgbImage::new(4001, 4000)
        .save(d.path().join("huge.png"))
        .unwrap();
    for name in ["text.png", "anim.gif", "cut.png", "huge.png", "missing.png"] {
        script
            .borrow_mut()
            .open
            .push_back(Some(d.path().join(name)));
        app.import_image();
        idle(&mut app);
        assert!(app.status.contains(name), "{}", app.status);
        assert_eq!(app.name, SAMPLE_NAME);
    }
    assert!(
        picture_io::load(&d.path().join("huge.png"))
            .unwrap_err()
            .contains("16 megapixels")
    );
    assert!(picture_io::load(Path::new("/")).is_err());
}

// covers: REQ-398
#[test]
fn the_export_writes_the_chosen_format_and_asks_before_replacing() {
    let (mut app, script) = start();
    let d = tempfile::tempdir().unwrap();
    assert_eq!(
        app.choice,
        ExportChoice {
            format: Format::Cube,
            size: 33
        }
    );
    app.grade.tune.brightness = 20.0;
    app.settle(false);

    let export_to = |app: &mut App, choice: ExportChoice, name: &str| {
        script
            .borrow_mut()
            .save
            .push_back(Some(d.path().join(name)));
        app.open_export();
        app.exporting = Some(choice);
        app.export_chosen();
        idle(app);
    };
    for format in Format::ALL {
        let name = format!("look.{}", format.extension());
        export_to(&mut app, ExportChoice { format, size: 17 }, &name);
        let bytes = std::fs::read(d.path().join(&name)).unwrap();
        let lut = parse_by_extension(format.extension(), &bytes).unwrap();
        assert_eq!(lut.size(), 17);
        // the colours of the preview
        let out = lut.sample([0.5; 3]);
        assert!(
            (out[0] - app.grade.apply([0.5; 3])[0]).abs() < 0.002,
            "{out:?}"
        );
        assert!(app.status.contains(&name), "{}", app.status);
    }
    // the extension is forced, and the choice is remembered
    export_to(
        &mut app,
        ExportChoice {
            format: Format::Cube,
            size: 17,
        },
        "plain",
    );
    assert!(d.path().join("plain.cube").exists() && !d.path().join("plain").exists());
    assert_eq!(
        app.choice,
        ExportChoice {
            format: Format::Cube,
            size: 17
        }
    );

    // an existing file: kept until the confirmation
    let target = d.path().join("kept.cube");
    std::fs::write(&target, "old").unwrap();
    for yes in [false, true] {
        export_to(
            &mut app,
            ExportChoice {
                format: Format::Cube,
                size: 17,
            },
            "kept",
        );
        assert!(app.replace.is_some());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        app.confirm_replace(yes);
        idle(&mut app);
        assert_eq!(std::fs::read_to_string(&target).unwrap() != "old", yes);
    }
    // a failed export writes nothing and says so
    export_to(
        &mut app,
        ExportChoice {
            format: Format::Cube,
            size: 17,
        },
        "no/such/x",
    );
    assert!(app.status.contains("not written"), "{}", app.status);
    let dark = videolore::lut::Lut::from_fn(17, |c| c.map(|v| v * 0.2));
    let why = export::write(&d.path().join("dark.3dl"), Format::ThreeDl, &dark).unwrap_err();
    assert!(why.contains("too dark"), "{why}");
    assert!(!d.path().join("dark.3dl").exists());
    // a cancelled save dialog
    script.borrow_mut().save.push_back(None);
    app.open_export();
    app.export_chosen();
    app.export_chosen();
    assert!(app.exporting.is_none() && app.replace.is_none());
}

/// Draws one frame and returns every text on screen with its place.
fn frame(
    ctx: &egui::Context,
    window: &mut ui::GeneratorApp,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100.0, 720.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| window.show(ui));
    let nodes = out
        .platform_output
        .accesskit_update
        .take()
        .map(|u| u.nodes)
        .unwrap_or_default();
    out.drop_without_applying_deltas();
    nodes
        .into_iter()
        .filter_map(|(_, n)| {
            let text = n.label().or(n.value())?.to_string();
            let b = n.bounds()?;
            let at = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
            Some((
                text,
                egui::Rect::from_min_max(at(b.x0, b.y0), at(b.x1, b.y1)),
            ))
        })
        .collect()
}

fn shown(ctx: &egui::Context, window: &mut ui::GeneratorApp) -> Vec<(String, egui::Rect)> {
    frame(ctx, window, Vec::new());
    frame(ctx, window, Vec::new())
}

fn find(texts: &[(String, egui::Rect)], label: &str) -> egui::Rect {
    texts
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("{label} is not on screen: {texts:?}"))
        .1
}

fn click(ctx: &egui::Context, window: &mut ui::GeneratorApp, label: &str) {
    let at = find(&shown(ctx, window), label).center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(
        ctx,
        window,
        vec![egui::Event::PointerMoved(at), button(true)],
    );
    frame(ctx, window, vec![button(false)]);
}

// covers: REQ-393
#[test]
fn the_window_has_the_picture_on_the_left_and_every_tool_on_the_right() {
    let (app, script) = start();
    let mut window = ui::GeneratorApp::new(app);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let texts = shown(&ctx, &mut window);
    let picture = find(&texts, "Picture");
    for tool in [
        ui::TUNE,
        ui::COLOUR,
        "Brightness",
        "Ambience",
        "Hue",
        "Luminance",
        "Black",
    ] {
        let at = find(&texts, tool);
        assert!(
            at.left() >= picture.right(),
            "{tool} is right of the picture"
        );
    }
    // the menu entries
    for (menu, entry, title) in [
        (ui::FILE, ui::IMPORT_IMAGE, "Import image"),
        (ui::FILE, ui::IMPORT_PAIR, "Choose the original picture"),
    ] {
        click(&ctx, &mut window, menu);
        click(&ctx, &mut window, entry);
        assert_eq!(script.borrow().titles.last().unwrap(), title);
    }
    window.app.grade.tune.shadows = 50.0;
    window.app.grade.colours.of_mut(Range::Blue).hue = 5.0;
    shown(&ctx, &mut window);
    click(&ctx, &mut window, "Blue •");
    assert_eq!(window.range, Range::Blue);
    click(&ctx, &mut window, ui::RESET_TUNE);
    assert_eq!(window.app.grade.tune, Default::default());
    click(&ctx, &mut window, ui::RESET_COLOUR);
    assert_eq!(window.app.grade, Grade::default());
    click(&ctx, &mut window, ui::EDIT);
    click(&ctx, &mut window, ui::UNDO);
    assert_eq!(window.app.grade.colours.of(Range::Blue).hue, 5.0);

    click(&ctx, &mut window, ui::HELP);
    click(&ctx, &mut window, ui::ABOUT);
    click(&ctx, &mut window, ui::CLOSE);
    assert!(!window.about);

    // the export window, its choices and the replace question
    let d = tempfile::tempdir().unwrap();
    let target = d.path().join("a.csp");
    std::fs::write(&target, "old").unwrap();
    for answer in [ui::CANCEL, ui::REPLACE] {
        click(&ctx, &mut window, ui::FILE);
        click(&ctx, &mut window, ui::EXPORT_LUT);
        click(&ctx, &mut window, ".csp");
        click(&ctx, &mut window, "17");
        script.borrow_mut().save.push_back(Some(target.clone()));
        click(&ctx, &mut window, ui::EXPORT);
        assert!(window.app.replace.is_some());
        click(&ctx, &mut window, answer);
        assert!(window.app.replace.is_none());
    }
    idle(&mut window.app);
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .starts_with("CSPLUTV100")
    );
    click(&ctx, &mut window, ui::FILE);
    click(&ctx, &mut window, ui::EXPORT_LUT);
    click(&ctx, &mut window, ui::CANCEL);
    assert!(window.app.exporting.is_none());
}

// covers: REQ-401
#[test]
fn the_window_is_named_and_the_program_uses_no_process_or_network() {
    let options = videolore_lut_generator::native_options();
    assert_eq!(
        options.viewport.app_id.as_deref(),
        Some("videolore-lut-generator")
    );
    assert!(options.viewport.icon.is_some());
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("videolore = { path = \"..\", default-features = false }"));
}

// covers: REQ-403
// covers: REQ-404
// covers: REQ-405
#[test]
fn the_editors_picture_becomes_the_main_one_and_the_lut_goes_back_with_its_token() {
    let dir = tempfile::tempdir().unwrap();
    let (root, bin) = (dir.path().join("handoff"), dir.path().join("bin"));
    let (mut app, script) = start();
    // not connected, then no editor open or installed: a message that names it
    app.send_to_editor();
    assert!(
        app.status.contains("videolore (the editor)"),
        "{}",
        app.status
    );
    app.connect(Link::open(root.clone(), Program::Generator, bin.clone()));
    app.send_to_editor();
    assert!(
        app.status.contains("videolore (the editor)"),
        "{}",
        app.status
    );
    assert!(!inbox::dir(&root, Program::Editor).exists());

    let editor = Link::open(root, Program::Editor, bin);
    let sent = picture(&dir.path().join("frame.png"), 40, 20, 3);
    let token = message::new_token();
    let m = Message::new(Kind::Picture, token.clone());
    editor
        .send(Program::Generator, &m, &std::fs::read(&sent).unwrap())
        .unwrap();
    std::thread::sleep(LOOK_EVERY);
    app.poll();
    idle(&mut app);
    assert_eq!(app.name, FROM_EDITOR);
    assert_eq!(app.picture.full, image::open(&sent).unwrap().into_rgb8());
    assert_eq!(app.frame.as_deref(), Some(token.as_str()));

    // the LUT of the settings, at the chosen size, with the token of the frame
    app.grade.tune.brightness = 20.0;
    app.settle(false);
    app.choice.size = 17;
    app.send_to_editor();
    idle(&mut app);
    assert_eq!(app.status, SENT);
    let got = editor.receive();
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].0.kind, got[0].0.token.as_str()),
        (Kind::Lut, token.as_str())
    );
    let lut = videolore::lut::parse(&std::fs::read(&got[0].1).unwrap()).unwrap();
    assert_eq!(lut.size(), 17);

    // a picture of a file has no clip: another token
    script.borrow_mut().open.push_back(Some(sent));
    app.import_image();
    idle(&mut app);
    assert_eq!(app.frame, None);
    app.send_to_editor();
    idle(&mut app);
    let got = editor.receive();
    assert_ne!(got[0].0.token, token);
}
