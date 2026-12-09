// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The editor's side of the LUT round trip (REQ-403 to REQ-405): sending the picture at the
//! playhead to the LUT generator and taking the LUT it sends back. The picture is drawn and
//! the LUT is read on threads; the tick collects them.

use super::*;
use crate::handoff::{Kind, Link, Message, Program, message};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How often the inbox is looked at.
const EVERY: Duration = Duration::from_millis(250);

/// The status after a send.
pub const SENT: &str = "The picture was sent to the LUT generator";
/// The status after a LUT of no clip was kept (REQ-404).
pub const KEPT: &str = "The LUT from the generator was added to the favourites of Apply LUT";
/// The message when the clip of the frame was removed meanwhile.
pub const CLIP_GONE: &str =
    "The clip the picture came from is no longer in the project: nothing was changed";

type Received = Result<(String, PathBuf), String>;

/// The hand-off of one run of the editor.
#[derive(Default)]
pub struct Session {
    /// Set by the real program; without it nothing is sent or received.
    pub link: Option<Link>,
    /// The clip each sent frame came from (this run and this project only).
    pending: HashMap<String, ClipId>,
    sending: Option<(ClipId, Receiver<Result<String, String>>)>,
    receiving: Vec<Receiver<Received>>,
    looked: Option<Instant>,
}

impl Session {
    /// Another project: the clips of the frames sent so far are not its clips.
    pub(super) fn forget(&mut self) {
        self.pending.clear();
        self.sending = None;
    }

    pub fn busy(&self) -> bool {
        self.sending.is_some() || !self.receiving.is_empty()
    }
}

/// The picture as an 8-bit RGB PNG.
fn png(frame: &Frame) -> Result<Vec<u8>, String> {
    let rgb: Vec<u8> = frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let image = image::RgbImage::from_raw(frame.width, frame.height, rgb)
        .ok_or("The picture could not be made")?;
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("The picture could not be made: {e}"))?;
    Ok(out.into_inner())
}

/// Checks a LUT that arrived and keeps the editor's own copy of it, named by its content.
fn keep(payload: &Path, folder: &Path) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    let bytes = crate::base::io::read_limited(payload, crate::lut::MAX_BYTES);
    let _ = std::fs::remove_file(payload);
    let bytes = bytes.map_err(|e| e.to_string())?;
    crate::lut::parse(&bytes).map_err(|e| format!("The LUT received cannot be used: {e}"))?;
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    let path = folder.join(format!("generator-{hash}.cube"));
    crate::base::private::private_dir(folder)
        .and_then(|()| crate::base::io::write_atomic(&path, &bytes))
        .map_err(|e| format!("The LUT received could not be kept: {e}"))?;
    Ok(path)
}

impl AppState {
    /// "Send frame to LUT generator": the picture at the playhead as the preview shows it,
    /// without the clip's own Apply LUT. The project does not change (REQ-403).
    pub(super) fn send_frame(&mut self) -> Result<(), String> {
        let link = self
            .handoff
            .link
            .as_ref()
            .ok_or_else(|| crate::siblings::missing_message(crate::siblings::GENERATOR))?;
        link.reachable(Program::Generator)?;
        let (i, _) = self
            .project
            .timeline
            .locate(self.playhead)
            .ok_or("Move the playhead onto a clip first")?;
        let clip = self.project.timeline.clips[i].id;
        let mut shown = self.shown_project().into_owned();
        shown
            .timeline
            .set_lut(FrameTarget::Clip(clip), None)
            .map_err(err)?;
        let draw = self.preview.grab(&shown, self.playhead)?;
        let Some(link) = self.handoff.link.as_ref() else {
            return Ok(());
        };
        let (root, programs) = (link.root().to_path_buf(), link.programs().to_path_buf());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let sent = draw().and_then(|frame| {
                let token = message::new_token();
                let m = Message::new(Kind::Picture, token.clone());
                Link::sender(root, Program::Editor, programs)
                    .send(Program::Generator, &m, &png(&frame)?)
                    .map(|()| token)
            });
            let _ = tx.send(sent);
        });
        self.handoff.sending = Some((clip, rx));
        self.status = "Sending the picture…".into();
        Ok(())
    }

    /// The tick: the outcome of a send, and the LUTs that arrived.
    pub(super) fn tick_handoff(&mut self, now: Instant) {
        if let Some((clip, rx)) = &self.handoff.sending {
            let clip = *clip;
            match rx.try_recv() {
                Ok(Ok(token)) => {
                    self.handoff.pending.insert(token, clip);
                    self.handoff.sending = None;
                    self.status = SENT.into();
                }
                Ok(Err(e)) => {
                    self.handoff.sending = None;
                    self.status = e;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.handoff.sending = None,
            }
        }
        self.look_for_luts(now);
        let mut done = Vec::new();
        self.handoff.receiving.retain(|rx| match rx.try_recv() {
            Ok(r) => {
                done.push(r);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        for r in done {
            if let Err(e) = r.and_then(|(token, path)| self.use_received(&token, path, now)) {
                self.status = e;
            }
        }
    }

    fn look_for_luts(&mut self, now: Instant) {
        if self
            .handoff
            .looked
            .is_some_and(|t| now.saturating_duration_since(t) < EVERY)
        {
            return;
        }
        self.handoff.looked = Some(now);
        let Some(link) = &self.handoff.link else {
            return;
        };
        let folder = link.received().to_path_buf();
        for (m, payload) in link.receive() {
            if m.kind != Kind::Lut {
                let _ = std::fs::remove_file(payload);
                continue;
            }
            let (tx, rx) = channel();
            let folder = folder.clone();
            std::thread::spawn(move || {
                let r = keep(&payload, &folder).map(|path| (m.token, path));
                let _ = tx.send(r);
            });
            self.handoff.receiving.push(rx);
            // a start by the generator shows the editor, not the splash
            self.popups.close(Popup::Splash);
        }
    }

    /// A LUT arrived: it goes to the clip its picture came from, as one undo step; without
    /// such a clip it is kept in the favourites (REQ-404, REQ-405).
    fn use_received(&mut self, token: &str, path: PathBuf, now: Instant) -> Result<(), String> {
        match self.handoff.pending.get(token).copied() {
            Some(clip) if self.project.timeline.get(clip).is_some() => {
                self.set_lut_file(FrameTarget::Clip(clip), &path, now)
            }
            Some(_) => Err(CLIP_GONE.into()),
            None => {
                self.dispatch(Command::SetFavouriteLut(path, true), now)?;
                self.status = KEPT.into();
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests;
