// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The state of the program, without drawing: the picture, the adjustments with their undo
//! steps, and the work asked of the worker thread. One preview is drawn at a time; the
//! settings changed meanwhile are drawn next (only the latest).

use crate::export::{self, DEFAULT_SIZE};
use crate::picture_io::{self, Picture};
use crate::worker::{self, Done, Job};
use eframe::egui::ColorImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;
use videolore::grade::Grade;
use videolore::lut::fit::PairFit;
use videolore::lut::write::Format;

/// The picture shown at the first start.
pub const SAMPLE: &[u8] = include_bytes!("../../assets/images/lut-generator-sample.png");
pub const SAMPLE_NAME: &str = "lut-generator-sample.png";
/// Most undo steps kept.
pub const MAX_UNDO: usize = 200;

/// The system's file dialogs (replaced in tests).
pub trait Dialogs {
    fn open_picture(&mut self, title: &str) -> Option<PathBuf>;
    fn save_lut(&mut self, format: Format) -> Option<PathBuf>;
}

pub struct NativeDialogs;

impl Dialogs for NativeDialogs {
    fn open_picture(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("Pictures (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_file()
    }

    fn save_lut(&mut self, format: Format) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Export LUT")
            .add_filter("LUT", &[format.extension()])
            .set_file_name(format!("my-look.{}", format.extension()))
            .save_file()
    }
}

/// What the export window holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportChoice {
    pub format: Format,
    pub size: usize,
}

pub struct App {
    dialogs: Box<dyn Dialogs>,
    pub grade: Grade,
    committed: Grade,
    undo: Vec<Grade>,
    pub picture: Arc<Picture>,
    /// The colour change of the two pictures, in pair mode.
    pub fit: Option<Arc<PairFit>>,
    pub name: String,
    pub status: String,
    /// The export window, when open.
    pub exporting: Option<ExportChoice>,
    pub choice: ExportChoice,
    /// An existing file waiting for the confirmation to be replaced.
    pub replace: Option<(PathBuf, ExportChoice)>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    waiting: usize,
    rendering: bool,
    stale: bool,
    drawn: Grade,
    /// The latest preview, until the window takes it.
    pub preview: Option<ColorImage>,
}

impl App {
    pub fn new(dialogs: Box<dyn Dialogs>) -> App {
        App::with_wake(dialogs, || {})
    }

    pub fn with_wake(dialogs: Box<dyn Dialogs>, wake: impl Fn() + Send + 'static) -> App {
        let (jobs, done) = worker::start(wake);
        let (full, status) = match picture_io::decode(SAMPLE) {
            Ok(p) => (p, String::new()),
            Err(e) => (
                image::RgbImage::new(1, 1),
                format!("The sample picture cannot be read: {e}"),
            ),
        };
        let choice = ExportChoice {
            format: Format::Cube,
            size: DEFAULT_SIZE,
        };
        let mut app = App {
            dialogs,
            grade: Grade::default(),
            committed: Grade::default(),
            undo: Vec::new(),
            picture: Arc::new(Picture::of(full)),
            fit: None,
            name: SAMPLE_NAME.into(),
            status,
            exporting: None,
            choice,
            replace: None,
            jobs,
            done,
            waiting: 0,
            rendering: false,
            stale: false,
            drawn: Grade::default(),
            preview: None,
        };
        app.redraw();
        app
    }

    fn send(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.waiting += 1;
        } else {
            self.status = "The background work stopped: restart the program.".into();
        }
    }

    /// Asks for a preview of the current settings, now or after the one being drawn.
    pub fn redraw(&mut self) {
        self.drawn = self.grade;
        if self.rendering {
            self.stale = true;
            return;
        }
        self.rendering = true;
        self.stale = false;
        self.send(Job::Render {
            picture: self.picture.clone(),
            fit: self.fit.clone(),
            grade: self.grade,
        });
    }

    /// Called every frame: a changed setting is drawn at once, and once no control is held
    /// it becomes one undo step (a whole slider drag is one step).
    pub fn settle(&mut self, held: bool) {
        if self.grade != self.drawn {
            self.redraw();
        }
        if !held && self.grade != self.committed {
            if self.undo.len() == MAX_UNDO {
                self.undo.remove(0);
            }
            self.undo.push(self.committed);
            self.committed = self.grade;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(g) = self.undo.pop() {
            self.grade = g;
            self.committed = g;
            self.redraw();
        }
    }

    /// Menu: Import image…
    pub fn import_image(&mut self) {
        if let Some(path) = self.dialogs.open_picture("Import image") {
            self.status = "Reading the picture…".into();
            self.send(Job::Open(path));
        }
    }

    /// Menu: Import pair… (the original, then the modified picture).
    pub fn import_pair(&mut self) {
        let Some(original) = self.dialogs.open_picture("Choose the original picture") else {
            return;
        };
        let Some(modified) = self.dialogs.open_picture("Choose the modified picture") else {
            return;
        };
        self.status = "Comparing the two pictures…".into();
        self.send(Job::Pair(original, modified));
    }

    /// Menu: Export LUT…
    pub fn open_export(&mut self) {
        self.exporting = Some(self.choice);
    }

    /// The Export button of the export window: asks where, and asks again before an existing
    /// file would be replaced.
    pub fn export_chosen(&mut self) {
        let Some(choice) = self.exporting.take() else {
            return;
        };
        self.choice = choice;
        let Some(path) = self.dialogs.save_lut(choice.format) else {
            return;
        };
        let path = export::with_extension(&path, choice.format);
        if path.symlink_metadata().is_ok() {
            self.replace = Some((path, choice));
        } else {
            self.start_export(path, choice);
        }
    }

    /// The answer to "replace the file?".
    pub fn confirm_replace(&mut self, yes: bool) {
        if let Some((path, choice)) = self.replace.take()
            && yes
        {
            self.start_export(path, choice);
        }
    }

    fn start_export(&mut self, path: PathBuf, choice: ExportChoice) {
        self.status = "Writing the LUT…".into();
        self.send(Job::Export {
            path,
            format: choice.format,
            size: choice.size,
            fit: self.fit.clone(),
            grade: self.grade,
        });
    }

    fn take(&mut self, done: Done) {
        self.waiting = self.waiting.saturating_sub(1);
        match done {
            Done::Opened { picture, fit, name } => {
                self.picture = picture;
                self.fit = fit;
                self.name = name;
                self.status.clear();
                self.redraw();
            }
            Done::Rendered(image) => {
                self.rendering = false;
                self.preview = Some(image);
                if self.stale {
                    self.redraw();
                }
            }
            Done::Exported(path) => self.status = format!("LUT written to {}", path.display()),
            Done::Failed(why) => self.status = why,
        }
    }

    /// Takes the finished work.
    pub fn poll(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.take(done);
        }
    }

    /// Waits until nothing is being worked on (tests); false after `limit` without news.
    pub fn wait_idle(&mut self, limit: Duration) -> bool {
        while self.waiting > 0 {
            match self.done.recv_timeout(limit) {
                Ok(done) => self.take(done),
                Err(_) => return false,
            }
        }
        true
    }
}
