// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The installer end to end in temporary folders: the command line, the window's pages and
//! what is installed and removed.

use eframe::egui;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use videolore_setup::install::{self, InstallError, Program, ROOT};
use videolore_setup::payload::{MANIFEST, Payload};
use videolore_setup::{System, cli, ui};

/// A payload of stub programs with its manifest.
fn payload(dir: &Path) -> PathBuf {
    let root = dir.join("payload");
    let mut manifest = String::new();
    for (folder, files) in [
        ("videolore", &["videolore", "notices/LICENSE"][..]),
        ("videolore-player", &["videolore-player"]),
        ("videolore-screen-spy", &["videolore-screen-spy"]),
        ("videolore-lut-generator", &["videolore-lut-generator"]),
        ("ffmpeg", &["ffmpeg", "ffprobe"]),
    ] {
        for file in files {
            let name = format!("{folder}/{file}");
            let path = root.join(&name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let content = format!("#!/bin/sh\n# {name}\n");
            std::fs::write(&path, &content).unwrap();
            let hash: String = Sha256::digest(content.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            manifest.push_str(&format!("{hash}  {name}\n"));
        }
    }
    std::fs::write(root.join(MANIFEST), manifest).unwrap();
    root
}

/// Every file under `dir`, relative to it.
fn files(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                todo.push(e.path());
            } else {
                let p = e.path();
                out.insert(p.strip_prefix(dir).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    out
}

struct Fake {
    home: PathBuf,
    appdir: Option<PathBuf>,
    refreshed: RefCell<usize>,
    windows: RefCell<usize>,
}

impl System for Fake {
    fn env(&self, key: &str) -> Option<OsString> {
        (key == "APPDIR")
            .then(|| self.appdir.clone().map(PathBuf::into_os_string))
            .flatten()
    }
    fn exe_dir(&self) -> Option<PathBuf> {
        None
    }
    fn data_dir(&self) -> Option<PathBuf> {
        Some(self.home.join(".local/share"))
    }
    fn refresh(&self, _data_dir: &Path) {
        *self.refreshed.borrow_mut() += 1;
    }
    fn window(&self, setup: ui::Setup) -> Result<(), String> {
        assert_eq!(setup.chosen.len(), 4);
        *self.windows.borrow_mut() += 1;
        Ok(())
    }
}

fn fake(dir: &Path) -> Fake {
    Fake {
        home: dir.join("home"),
        appdir: Some(dir.to_path_buf()),
        refreshed: RefCell::new(0),
        windows: RefCell::new(0),
    }
}

fn run(system: &Fake, args: &[&str]) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    cli::run(
        args.iter().map(OsString::from).collect(),
        system,
        &mut |l| said.push(l.to_string()),
    )?;
    Ok(said)
}

// covers: REQ-388, REQ-401
#[test]
fn only_the_chosen_programs_get_files_and_menu_entries() {
    let d = tempfile::tempdir().unwrap();
    payload(d.path());
    let system = fake(d.path());
    let data = system.data_dir().unwrap();
    let said = run(&system, &["--install", "player"]).unwrap();
    assert_eq!(said, ["installed: videolore-player"]);
    let got = files(&data);
    for f in [
        "videolore/videolore-player/videolore-player",
        "videolore/ffmpeg/ffmpeg",
        "videolore/ffmpeg/ffprobe",
        "applications/videolore-player.desktop",
        "icons/hicolor/256x256/apps/videolore-player.png",
        "videolore/install.json",
    ] {
        assert!(got.contains(f), "{f}: {got:?}");
    }
    for absent in [
        "videolore/videolore/",
        "screen-spy",
        "lut-generator",
        "vlproj",
        "mime/",
    ] {
        assert!(got.iter().all(|f| !f.contains(absent)), "{absent}: {got:?}");
    }
    let entry =
        std::fs::read_to_string(data.join("applications/videolore-player.desktop")).unwrap();
    assert!(entry.contains(&format!(
        "Exec=\"{}\" %f",
        data.join("videolore/videolore-player/videolore-player").display()
    )));
    assert!(entry.contains("MimeType=video/mp4;"));
    // the programs find the ffmpeg there
    assert_eq!(
        videolore::ffmpeg::shared_dir("linux", |k| {
            (k == "HOME").then(|| system.home.clone().into_os_string())
        }),
        Some(data.join("videolore/ffmpeg"))
    );
    // installing the others later keeps the player: four menu entries
    run(&system, &["--install", "editor,screen-spy,lut-generator"]).unwrap();
    let got = files(&data);
    assert_eq!(
        got.iter().filter(|f| f.ends_with(".desktop")).count(),
        4,
        "{got:?}"
    );
    assert!(got.contains("mime/packages/videolore.xml"));
    let editor = std::fs::read_to_string(data.join("applications/videolore.desktop")).unwrap();
    assert!(editor.contains("MimeType=application/x-videolore-project;"));
    // the editor's own start-up integration stays off: no marker next to its program
    assert!(!got.contains("videolore/videolore/.videolore-bundle"));
    assert_eq!(*system.refreshed.borrow(), 2);
}

// covers: REQ-388
#[test]
fn uninstalling_removes_the_programs_and_nothing_of_the_user() {
    let d = tempfile::tempdir().unwrap();
    let root = payload(d.path());
    let data = d.path().join("data");
    // the user's own files: a project in the data folder and one inside a program's folder
    let theirs = ["videolore/models/speech.bin", "applications/other.desktop"];
    for f in theirs {
        std::fs::create_dir_all(data.join(f).parent().unwrap()).unwrap();
        std::fs::write(data.join(f), "mine").unwrap();
    }
    let system = fake(d.path());
    let target = data.to_str().unwrap();
    let payload_arg = root.to_str().unwrap();
    run(
        &system,
        &[
            "--payload",
            payload_arg,
            "--target",
            target,
            "--install",
            "all",
        ],
    )
    .unwrap();
    std::fs::write(data.join("videolore/videolore/holiday.vlproj"), "project").unwrap();
    run(&system, &["--target", target, "--uninstall"]).unwrap();
    let left = files(&data);
    let want: BTreeSet<String> = theirs
        .into_iter()
        .chain(["videolore/videolore/holiday.vlproj"])
        .map(str::to_string)
        .collect();
    assert_eq!(left, want);
    assert!(!data.join("videolore/ffmpeg").exists());
    let e = run(&system, &["--target", target, "--uninstall"]).unwrap_err();
    assert!(e.contains("not installed"), "{e}");
}

// covers: REQ-388
#[test]
fn damaged_files_foreign_folders_and_changed_records_stop_the_work() {
    let d = tempfile::tempdir().unwrap();
    let root = payload(d.path());
    let data = d.path().join("data");
    let p = Payload::open(&root).unwrap();
    let all: BTreeSet<Program> = Program::ALL.into();
    let go =
        |programs: &BTreeSet<Program>| install::install(&p, programs, &data, "1.0.0", &mut |_| {});
    assert!(matches!(go(&BTreeSet::new()), Err(InstallError::Nothing)));
    // a folder somebody else made is never overwritten
    let foreign = data.join("videolore/ffmpeg");
    std::fs::create_dir_all(&foreign).unwrap();
    std::fs::write(foreign.join("ffmpeg"), "theirs").unwrap();
    assert!(matches!(go(&all), Err(InstallError::Foreign(_))));
    assert_eq!(files(&data).len(), 1);
    std::fs::remove_dir_all(&data).unwrap();
    // one damaged file: nothing at all is copied
    std::fs::write(root.join("videolore-screen-spy/videolore-screen-spy"), "x").unwrap();
    let e = go(&all).unwrap_err();
    assert!(e.to_string().contains("checksum"), "{e}");
    assert!(files(&data).is_empty());
    // the progress goes from the first check to the last copy
    let mut seen = Vec::new();
    let some = BTreeSet::from([Program::Editor]);
    install::install(&p, &some, &data, "1.0.0", &mut |v| seen.push(v)).unwrap();
    assert!(seen.windows(2).all(|w| w[0] < w[1]) && seen.last() == Some(&1.0));
    // a record that names a file outside the folder is refused
    let record = data.join(ROOT).join(install::RECORD);
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, text.replace("applications/", "../applications/")).unwrap();
    assert!(matches!(
        install::uninstall(&data),
        Err(InstallError::Record(_))
    ));
    std::fs::write(&record, "not json").unwrap();
    assert!(matches!(
        install::read_record(&data),
        Err(InstallError::Record(_))
    ));
}

// covers: REQ-388
#[test]
fn the_command_line_is_checked_and_the_window_opens_without_arguments() {
    let d = tempfile::tempdir().unwrap();
    payload(d.path());
    let mut system = fake(d.path());
    run(&system, &[]).unwrap();
    assert_eq!(*system.windows.borrow(), 1);
    assert!(run(&system, &["--help"]).unwrap()[0].starts_with("usage:"));
    for bad in [
        &["--nope"][..],
        &["--install"],
        &["--install", "editor,radio"],
        &["--target"],
    ] {
        assert!(run(&system, bad).is_err(), "{bad:?}");
    }
    assert_eq!(cli::programs("all").unwrap().len(), 4);
    system.appdir = None;
    let e = run(&system, &["--install", "all"]).unwrap_err();
    assert!(e.contains("no files"), "{e}");
    assert_eq!(
        videolore_setup::run(vec!["--help".into()], &system),
        std::process::ExitCode::SUCCESS
    );
    assert_eq!(
        videolore_setup::run(vec!["--nope".into()], &system),
        std::process::ExitCode::FAILURE
    );
    let options = videolore_setup::native_options();
    assert_eq!(options.viewport.title.as_deref(), Some(ui::TITLE));
}

/// One frame of the window; the texts of every widget on it.
fn frame(
    ctx: &egui::Context,
    setup: &mut ui::Setup,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(ui::SIZE[0], ui::SIZE[1]),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(input, |ui| setup.show(ui));
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        if let egui::Shape::Text(t) = &clipped.shape {
            texts.push((t.galley.text().to_string(), t.visual_bounding_rect()));
        }
    }
    out.drop_without_applying_deltas();
    texts
}

fn click(ctx: &egui::Context, setup: &mut ui::Setup, label: &str) {
    let texts = frame(ctx, setup, Vec::new());
    let at = texts
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("no {label} in {texts:?}"))
        .1
        .center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(ctx, setup, vec![egui::Event::PointerMoved(at)]);
    frame(ctx, setup, vec![button(true)]);
    frame(ctx, setup, vec![button(false)]);
}

fn wait_for_end(ctx: &egui::Context, setup: &mut ui::Setup) -> (String, bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        frame(ctx, setup, Vec::new());
        if let ui::Page::End(text, good) = &setup.page {
            return (text.clone(), *good);
        }
        assert!(Instant::now() < deadline, "the copy does not end");
        std::thread::yield_now();
    }
}

// covers: REQ-388
#[test]
fn the_window_asks_installs_the_ticked_programs_and_uninstalls() {
    let d = tempfile::tempdir().unwrap();
    let root = payload(d.path());
    let data = d.path().join("data");
    let ctx = egui::Context::default();
    let mut setup = ui::Setup::new(Ok(Payload::open(&root).unwrap()), data.clone(), None);
    let shown: Vec<String> = frame(&ctx, &mut setup, Vec::new())
        .into_iter()
        .map(|t| t.0)
        .collect();
    for p in Program::ALL {
        assert!(shown.iter().any(|t| t == p.title()), "{shown:?}");
    }
    assert!(!shown.iter().any(|t| t == ui::UNINSTALL));
    // untick the editor and the recorder: only the player is installed
    click(&ctx, &mut setup, Program::Editor.title());
    click(&ctx, &mut setup, Program::ScreenSpy.title());
    click(&ctx, &mut setup, Program::LutGenerator.title());
    assert_eq!(setup.chosen, BTreeSet::from([Program::Player]));
    click(&ctx, &mut setup, ui::INSTALL);
    let (text, good) = wait_for_end(&ctx, &mut setup);
    assert!(good, "{text}");
    let got = files(&data);
    assert!(got.contains("videolore/videolore-player/videolore-player"));
    assert!(!got.contains("videolore/videolore/videolore"));
    // opened again: it offers to remove what it installed
    let record = install::read_record(&data).unwrap();
    let mut again = ui::Setup::new(Err("no files".into()), data.clone(), record);
    click(&ctx, &mut again, ui::INSTALL);
    assert!(matches!(&again.page, ui::Page::End(t, false) if t == "no files"));
    click(&ctx, &mut again, ui::BACK);
    click(&ctx, &mut again, ui::UNINSTALL);
    assert!(matches!(&again.page, ui::Page::End(t, true) if t == ui::REMOVED));
    assert!(files(&data).is_empty());
    again.uninstall();
    assert!(matches!(&again.page, ui::Page::End(_, false)));
    click(&ctx, &mut again, ui::CLOSE);
    // a failed copy says why
    std::fs::write(root.join("ffmpeg/ffmpeg"), "x").unwrap();
    let mut bad = ui::Setup::new(Ok(Payload::open(&root).unwrap()), data, None);
    bad.start_install();
    let (text, good) = wait_for_end(&ctx, &mut bad);
    assert!(!good && text.contains("checksum"), "{text}");
}
