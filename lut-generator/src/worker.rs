// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! One thread that does the slow work, so that the window never waits: reading and fitting
//! pictures, drawing the preview and writing the LUT.

use crate::export;
use crate::picture_io::{self, Picture};
use eframe::egui::ColorImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use videolore::grade::Grade;
use videolore::handoff::{Kind, Link, Message, Program};
use videolore::lut::fit::{Accumulator, PairFit};
use videolore::lut::write::Format;

pub enum Job {
    /// One picture.
    Open(PathBuf),
    /// An original and a modified picture.
    Pair(PathBuf, PathBuf),
    /// The picture the editor sent, with the token of its frame; the file is removed.
    Receive(String, PathBuf),
    /// Sends the LUT of the settings to the editor.
    Send {
        link: Link,
        token: String,
        size: usize,
        fit: Option<Arc<PairFit>>,
        grade: Grade,
    },
    Render {
        picture: Arc<Picture>,
        fit: Option<Arc<PairFit>>,
        grade: Grade,
    },
    Export {
        path: PathBuf,
        format: Format,
        size: usize,
        fit: Option<Arc<PairFit>>,
        grade: Grade,
    },
}

pub enum Done {
    Opened {
        picture: Arc<Picture>,
        fit: Option<Arc<PairFit>>,
        name: String,
    },
    Rendered(ColorImage),
    Exported(PathBuf),
    /// A picture of the editor.
    Received {
        picture: Arc<Picture>,
        token: String,
    },
    Sent,
    /// The job failed; nothing changed.
    Failed(String),
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn pair(original: PathBuf, modified: PathBuf) -> Result<Done, String> {
    let a = picture_io::load(&original)?;
    let b = picture_io::load(&modified)?;
    if a.dimensions() != b.dimensions() {
        return Err(format!(
            "The two pictures must have the same size: the original is {} x {}, the modified \
             one is {} x {}.",
            a.width(),
            a.height(),
            b.width(),
            b.height()
        ));
    }
    let mut pairs = Accumulator::new();
    for (o, m) in a.pixels().zip(b.pixels()) {
        pairs.add(o.0, m.0);
    }
    Ok(Done::Opened {
        picture: Arc::new(Picture::of(a)),
        fit: Some(Arc::new(pairs.finish())),
        name: format!("{} and {}", name_of(&original), name_of(&modified)),
    })
}

/// The preview: every pixel of the small copy through the same adjustments as the table,
/// shared between the processor's threads.
pub fn render(picture: &Picture, fit: Option<&PairFit>, grade: &Grade) -> ColorImage {
    let p = &picture.preview;
    let source = p.as_raw();
    let mut rgb = vec![0u8; source.len()];
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let part = (source.len() / 3).div_ceil(threads).max(1) * 3;
    std::thread::scope(|scope| {
        for (from, to) in source.chunks(part).zip(rgb.chunks_mut(part)) {
            scope.spawn(move || {
                let pixels = from.as_chunks::<3>().0.iter();
                for (pixel, out) in pixels.zip(to.as_chunks_mut::<3>().0) {
                    let c = pixel.map(|v| f32::from(v) / 255.0);
                    let v = grade.apply(fit.map_or(c, |f| f.apply(c)));
                    *out = v.map(|v| (v * 255.0).round() as u8);
                }
            });
        }
    });
    ColorImage::from_rgb([p.width() as usize, p.height() as usize], &rgb)
}

fn run(job: Job) -> Done {
    let done = match job {
        Job::Open(path) => picture_io::load(&path).map(|full| Done::Opened {
            picture: Arc::new(Picture::of(full)),
            fit: None,
            name: name_of(&path),
        }),
        Job::Pair(original, modified) => pair(original, modified),
        Job::Receive(token, path) => {
            let picture = picture_io::load(&path);
            let _ = std::fs::remove_file(&path);
            picture.map(|full| Done::Received {
                picture: Arc::new(Picture::of(full)),
                token,
            })
        }
        Job::Send {
            link,
            token,
            size,
            fit,
            grade,
        } => {
            let table = export::table(&grade, fit.as_deref(), size);
            Format::Cube
                .bytes(&table)
                .map_err(|e| format!("The LUT could not be made: {e}"))
                .and_then(|bytes| {
                    link.send(Program::Editor, &Message::new(Kind::Lut, token), &bytes)
                })
                .map(|()| Done::Sent)
        }
        Job::Render {
            picture,
            fit,
            grade,
        } => Ok(Done::Rendered(render(&picture, fit.as_deref(), &grade))),
        Job::Export {
            path,
            format,
            size,
            fit,
            grade,
        } => {
            let table = export::table(&grade, fit.as_deref(), size);
            export::write(&path, format, &table).map(|()| Done::Exported(path))
        }
    };
    done.unwrap_or_else(Done::Failed)
}

/// Starts the thread. It ends when the sender is dropped.
pub fn start(wake: impl Fn() + Send + 'static) -> (Sender<Job>, Receiver<Done>) {
    let (jobs, inbox) = channel::<Job>();
    let (outbox, done) = channel::<Done>();
    std::thread::spawn(move || {
        for job in inbox {
            if outbox.send(run(job)).is_err() {
                break;
            }
            wake();
        }
    });
    (jobs, done)
}
