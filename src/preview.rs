// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Preview playback. ffmpeg renders the edited timeline (fades, music, subtitles included)
//! from the playhead as raw RGBA frames (<= 360p) and s16le PCM on stdout.
//!
//! * **Clock:** the wall clock is the master. Audio is corrected towards it (dropping or
//!   padding samples when it drifts more than 40 ms), so the video never waits for audio.
//! * **Playback** needs two ffmpeg processes (video + audio), started together from a
//!   worker thread so the UI never waits for a free slot.
//! * **Still frames** (paused): a single-input render of the frame at the playhead. A frame
//!   is rendered only when its [`FrameKey`] differs from the one shown, after an 80 ms quiet
//!   period, through a latest-only mailbox (an older pending or running render is dropped).
//! * Proxies are used when ready and enabled.

use crate::export::write_subtitles;
use crate::ffmpeg::{FfVersion, Process, Runner};
use crate::hwdec::{self, Decoder};
use crate::hwenc::Codec;
use crate::jobs::Limited;
use crate::project::Project;
use crate::render::{self, FrameKey, Geometry, Source};
use crate::time::Micros;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The format of each video file a preview run of `project` reads, by the argument that
/// names it (`file:<path>`). A preview copy is always H.264.
fn input_codecs(project: &Project, src: Source) -> HashMap<OsString, Codec> {
    let mut known: HashMap<OsString, Codec> = project
        .media
        .iter()
        .filter_map(|m| {
            let path = src.path_of(m);
            let codec = if path == m.path {
                Codec::from_name(m.format.vcodec.as_deref()?)?
            } else {
                Codec::H264
            };
            Some((crate::ffmpeg::file_arg(&path), codec))
        })
        .collect();
    // an overlay file is always decoded in software: a hardware decoder may drop its alpha
    // channel (ADR-233); a file that is also a clip is software-decoded here too
    for o in project.timeline.clip_overlaps.iter().flat_map(|c| &c.items) {
        known.remove(&crate::ffmpeg::file_arg(std::path::Path::new(&o.path)));
    }
    known
}

/// Frames buffered between the decoder and the UI.
pub const FRAME_BUFFER: usize = 8;
/// Quiet period before a still frame is rendered (edit bursts are coalesced).
pub const STILL_DEBOUNCE: Duration = Duration::from_millis(80);
/// Audio is corrected when it drifts more than this from the wall clock.
pub const DRIFT_THRESHOLD: Micros = Micros(40_000);

/// One decoded preview frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub pts: Micros,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What to do to bring the audio back to the wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    None,
    /// Skip this many frames (audio is late).
    Drop(u64),
    /// Play this many frames of silence (audio is early).
    Pad(u64),
}

/// Compares the audio stream position with the wall clock (both in frames at `rate`).
pub fn audio_correction(stream_frames: u64, wall_frames: u64, rate: u32) -> Correction {
    let threshold = u64::from(rate) * DRIFT_THRESHOLD.0 as u64 / 1_000_000;
    if wall_frames > stream_frames + threshold {
        Correction::Drop(wall_frames - stream_frames)
    } else if stream_frames > wall_frames + threshold {
        Correction::Pad(stream_frames - wall_frames)
    } else {
        Correction::None
    }
}

/// PCM shared between the decoder thread and the audio device callback.
#[derive(Debug)]
pub struct AudioBuffer {
    samples: Mutex<VecDeque<i16>>,
    channels: u16,
    /// Frames of the stream used so far (played or dropped): the audio clock.
    consumed: AtomicU64,
    /// Frames handed to the device, silence included.
    device: AtomicU64,
    /// Frames still to drop from data not received yet.
    owed_drop: AtomicU64,
    /// Frames of silence still to play before the next samples.
    owed_silence: AtomicU64,
    /// Decoder reached the end.
    finished: AtomicBool,
    /// The last samples handed to the device, for who draws the sound (REQ-413); empty and
    /// never filled unless [`AudioBuffer::keeping`] made the buffer.
    heard: Mutex<VecDeque<i16>>,
    keep: usize,
}

impl Default for AudioBuffer {
    fn default() -> Self {
        AudioBuffer::new(2)
    }
}

impl AudioBuffer {
    /// Max samples kept in memory (about one second of stereo 48 kHz), whatever the file.
    pub const CAP: usize = 96_000;

    pub fn new(channels: u16) -> AudioBuffer {
        AudioBuffer {
            samples: Mutex::new(VecDeque::new()),
            channels: channels.max(1),
            consumed: AtomicU64::new(0),
            device: AtomicU64::new(0),
            owed_drop: AtomicU64::new(0),
            owed_silence: AtomicU64::new(0),
            finished: AtomicBool::new(false),
            heard: Mutex::new(VecDeque::new()),
            keep: 0,
        }
    }

    /// A buffer that remembers the last `frames` frames it played.
    pub fn keeping(channels: u16, frames: usize) -> AudioBuffer {
        let mut b = AudioBuffer::new(channels);
        b.keep = frames * b.ch();
        // reserved here: the device callback does not allocate while it fits
        b.heard = Mutex::new(VecDeque::with_capacity(b.keep + AudioBuffer::CAP));
        b
    }

    /// The remembered frames, each mixed to one channel, oldest first.
    pub fn heard(&self) -> Vec<i16> {
        let ch = self.ch();
        let Ok(q) = self.heard.lock() else {
            return Vec::new();
        };
        let mut sum = 0i32;
        let mut mono = Vec::with_capacity(q.len() / ch);
        for (i, s) in q.iter().enumerate() {
            sum += i32::from(*s);
            if i % ch == ch - 1 {
                mono.push((sum / ch as i32) as i16);
                sum = 0;
            }
        }
        mono
    }

    fn ch(&self) -> usize {
        usize::from(self.channels)
    }

    /// Appends decoded samples, first paying any pending drop.
    pub fn push(&self, data: &[i16]) {
        let owed = self.owed_drop.load(Ordering::SeqCst) as usize;
        let skip_frames = owed.min(data.len() / self.ch());
        if skip_frames > 0 {
            self.owed_drop
                .fetch_sub(skip_frames as u64, Ordering::SeqCst);
            self.consumed
                .fetch_add(skip_frames as u64, Ordering::SeqCst);
        }
        if let Ok(mut q) = self.samples.lock() {
            q.extend(data[skip_frames * self.ch()..].iter().copied());
        }
    }

    pub fn len(&self) -> usize {
        self.samples.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Fills `out` (interleaved) with samples mapped by `conv`; silence when starved or
    /// while padding.
    pub fn pull<T>(&self, out: &mut [T], conv: impl Fn(i16) -> T) {
        let ch = self.ch();
        let frames = out.len() / ch;
        let pad = (self.owed_silence.load(Ordering::SeqCst) as usize).min(frames);
        self.owed_silence.fetch_sub(pad as u64, Ordering::SeqCst);
        let mut taken = 0usize;
        let mut heard = (self.keep > 0).then(|| self.heard.lock().ok()).flatten();
        if let Ok(mut q) = self.samples.lock() {
            for (i, o) in out.iter_mut().enumerate() {
                let sample = if i < pad * ch {
                    0
                } else {
                    match q.pop_front() {
                        Some(s) => {
                            taken += 1;
                            s
                        }
                        None => 0,
                    }
                };
                *o = conv(sample);
                if let Some(h) = heard.as_mut() {
                    h.push_back(sample);
                }
            }
        }
        if let Some(h) = heard.as_mut() {
            let extra = h.len().saturating_sub(self.keep);
            h.drain(..extra);
        }
        self.consumed
            .fetch_add((taken / ch) as u64, Ordering::SeqCst);
        self.device.fetch_add(frames as u64, Ordering::SeqCst);
    }

    /// Stream position in frames, counting corrections already decided.
    pub fn position_frames(&self) -> u64 {
        (self.consumed.load(Ordering::SeqCst) + self.owed_drop.load(Ordering::SeqCst))
            .saturating_sub(self.owed_silence.load(Ordering::SeqCst))
    }

    /// Frames handed to the device so far.
    pub fn device_frames(&self) -> u64 {
        self.device.load(Ordering::SeqCst)
    }

    /// Applies a correction.
    pub fn correct(&self, c: Correction) {
        match c {
            Correction::None => {}
            Correction::Drop(n) => {
                let ch = self.ch();
                let mut dropped = 0u64;
                if let Ok(mut q) = self.samples.lock() {
                    let k = (n as usize).min(q.len() / ch);
                    q.drain(..k * ch);
                    dropped = k as u64;
                }
                self.consumed.fetch_add(dropped, Ordering::SeqCst);
                self.owed_drop.fetch_add(n - dropped, Ordering::SeqCst);
            }
            Correction::Pad(n) => {
                self.owed_silence.fetch_add(n, Ordering::SeqCst);
            }
        }
    }
}

/// Where preview audio goes.
pub trait AudioSink {
    /// Device sample rate and channel count (what ffmpeg must produce).
    fn format(&self) -> (u32, u16);
    /// Starts pulling from `buffer`. Returns false when no audio can be played.
    fn play(&mut self, buffer: Arc<AudioBuffer>) -> bool;
    fn stop(&mut self);
}

/// No audio device: the preview is silent.
#[derive(Debug, Default)]
pub struct NullSink;

impl AudioSink for NullSink {
    fn format(&self) -> (u32, u16) {
        (render::SAMPLE_RATE, 2)
    }
    fn play(&mut self, _buffer: Arc<AudioBuffer>) -> bool {
        false
    }
    fn stop(&mut self) {}
}

#[cfg(feature = "audio")]
mod device {
    //! cpal output (thin glue, exercised manually: CI machines have no sound card).
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};

    pub struct CpalSink {
        device: cpal::Device,
        config: cpal::StreamConfig,
        format: SampleFormat,
        stream: Option<cpal::Stream>,
    }

    impl CpalSink {
        pub fn new() -> Option<CpalSink> {
            let device = cpal::default_host().default_output_device()?;
            let supported = device.default_output_config().ok()?;
            Some(CpalSink {
                format: supported.sample_format(),
                config: supported.config(),
                device,
                stream: None,
            })
        }

        fn build<T: SizedSample + FromSample<i16> + Send + 'static>(
            &self,
            buffer: Arc<AudioBuffer>,
        ) -> Option<cpal::Stream> {
            self.device
                .build_output_stream::<T, _, _>(
                    self.config,
                    move |out: &mut [T], _| buffer.pull(out, T::from_sample),
                    |_| {},
                    None,
                )
                .ok()
        }
    }

    impl AudioSink for CpalSink {
        fn format(&self) -> (u32, u16) {
            (self.config.sample_rate, self.config.channels)
        }

        fn play(&mut self, buffer: Arc<AudioBuffer>) -> bool {
            self.stop();
            let stream = match self.format {
                SampleFormat::F32 => self.build::<f32>(buffer),
                SampleFormat::I16 => self.build::<i16>(buffer),
                SampleFormat::U16 => self.build::<u16>(buffer),
                SampleFormat::I32 => self.build::<i32>(buffer),
                _ => None,
            };
            match stream {
                Some(s) if s.play().is_ok() => {
                    self.stream = Some(s);
                    true
                }
                _ => false,
            }
        }

        fn stop(&mut self) {
            self.stream = None;
        }
    }
}

/// The best available sink: the default sound device, or [`NullSink`].
pub fn default_sink() -> Box<dyn AudioSink> {
    #[cfg(feature = "audio")]
    if let Some(s) = device::CpalSink::new() {
        return Box::new(s);
    }
    Box::new(NullSink)
}

/// Processes of a playback run (killable from the UI thread) and the stop flag.
struct Worker {
    stop: Arc<AtomicBool>,
    processes: Arc<Mutex<Vec<Box<dyn Process>>>>,
}

impl Worker {
    fn new() -> Worker {
        Worker {
            stop: Arc::new(AtomicBool::new(false)),
            processes: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut ps) = self.processes.lock() {
            for p in ps.iter_mut() {
                p.kill();
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_frames(
    mut out: Box<dyn Read + Send>,
    g: Geometry,
    from: Micros,
    stop: &AtomicBool,
    tx: &std::sync::mpsc::SyncSender<Frame>,
) {
    let size = g.width as usize * g.height as usize * 4;
    let mut n = 0i64;
    while !stop.load(Ordering::SeqCst) {
        let mut buf = vec![0u8; size];
        if out.read_exact(&mut buf).is_err() {
            break;
        }
        let frame = Frame {
            pts: from + g.fps.frame_time(n),
            width: g.width,
            height: g.height,
            rgba: buf,
        };
        if tx.send(frame).is_err() {
            break;
        }
        n += 1;
    }
}

fn read_audio(mut out: Box<dyn Read + Send>, buffer: &AudioBuffer, stop: &AtomicBool) {
    let mut bytes = [0u8; 8192];
    let mut carry: Option<u8> = None;
    'outer: while !stop.load(Ordering::SeqCst) {
        let n = match out.read(&mut bytes) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut data: Vec<u8> = carry.take().into_iter().collect();
        data.extend_from_slice(&bytes[..n]);
        if data.len() % 2 == 1 {
            carry = data.pop();
        }
        // `data` has an even length here, so the remainder is always empty.
        let (pairs, _) = data.as_chunks::<2>();
        let samples: Vec<i16> = pairs.iter().map(|&p| i16::from_le_bytes(p)).collect();
        while buffer.len() > AudioBuffer::CAP {
            if stop.load(Ordering::SeqCst) {
                break 'outer;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        buffer.push(&samples);
    }
    buffer.finished.store(true, Ordering::SeqCst);
}

/// Sent on the error channel when a run that decodes with the video hardware ended badly
/// (REQ-214): the preview goes on in software, without a message.
const HW_DECODE_FAILED: &str = "\u{0}hardware decoding failed";

/// Everything playback needs, moved into its worker thread.
struct PlaybackJob {
    runner: Limited,
    ffmpeg: PathBuf,
    cwd: PathBuf,
    video: Vec<OsString>,
    audio: Option<(Vec<OsString>, Arc<AudioBuffer>)>,
    geometry: Geometry,
    from: Micros,
    /// The video process decodes with the video hardware.
    hw: bool,
}

/// Starts a playback run: spawning waits for scheduler slots inside the thread.
fn start_playback(job: PlaybackJob, errors: Sender<String>) -> (Worker, Receiver<Frame>) {
    let worker = Worker::new();
    let (tx, rx) = sync_channel(FRAME_BUFFER);
    let stop = Arc::clone(&worker.stop);
    let processes = Arc::clone(&worker.processes);
    std::thread::spawn(move || {
        let runner = job.runner.cancellable(Arc::clone(&stop));
        let ff = job.ffmpeg.as_path();
        let spawned = match &job.audio {
            Some((aargs, _)) => runner
                .spawn_pair((ff, &job.video), (ff, aargs), Some(&job.cwd))
                .map(|(v, a)| (v, Some(a))),
            None => runner
                .spawn_in(ff, &job.video, Some(&job.cwd))
                .map(|v| (v, None)),
        };
        let (mut vp, ap) = match spawned {
            Ok(p) => p,
            Err(e) => {
                if !stop.load(Ordering::SeqCst) {
                    let _ = errors.send(e.to_string());
                }
                return;
            }
        };
        let vout = vp.take_stdout();
        let mut audio_reader = None;
        if let (Some(mut ap), Some((_, buf))) = (ap, job.audio) {
            if let Some(aout) = ap.take_stdout() {
                let stop = Arc::clone(&stop);
                audio_reader = Some(std::thread::spawn(move || read_audio(aout, &buf, &stop)));
            }
            if let Ok(mut ps) = processes.lock() {
                ps.push(ap);
            }
        }
        if let Ok(mut ps) = processes.lock() {
            ps.push(vp);
            if stop.load(Ordering::SeqCst) {
                ps.iter_mut().for_each(|p| p.kill());
            }
        }
        if let Some(out) = vout {
            read_frames(out, job.geometry, job.from, &stop, &tx);
        }
        drop(tx);
        if job.hw && !stop.load(Ordering::SeqCst) {
            // the video process is the last one started; its end tells whether the hardware
            // decoder worked
            let ended = processes
                .lock()
                .ok()
                .and_then(|mut ps| ps.last_mut().map(|p| p.wait()));
            if !ended.is_some_and(|r| r.is_ok_and(|o| o.success)) && !stop.load(Ordering::SeqCst) {
                let _ = errors.send(HW_DECODE_FAILED.to_string());
            }
        }
        if let Some(t) = audio_reader {
            let _ = t.join();
        }
    });
    (worker, rx)
}

/// The playback of a sound alone: one process, no pictures.
fn start_sound(
    runner: Limited,
    ffmpeg: PathBuf,
    args: Vec<OsString>,
    buffer: Arc<AudioBuffer>,
    errors: Sender<String>,
) -> (Worker, Receiver<Frame>) {
    let worker = Worker::new();
    let (tx, rx) = sync_channel(1);
    let stop = Arc::clone(&worker.stop);
    let processes = Arc::clone(&worker.processes);
    std::thread::spawn(move || {
        let runner = runner.cancellable(Arc::clone(&stop));
        let mut process = match runner.spawn_in(&ffmpeg, &args, None) {
            Ok(p) => p,
            Err(e) => {
                if !stop.load(Ordering::SeqCst) {
                    let _ = errors.send(e.to_string());
                }
                return;
            }
        };
        let out = process.take_stdout();
        if let Ok(mut ps) = processes.lock() {
            ps.push(process);
            if stop.load(Ordering::SeqCst) {
                ps.iter_mut().for_each(|p| p.kill());
            }
        }
        if let Some(out) = out {
            read_audio(out, &buffer, &stop);
        }
        drop(tx);
    });
    (worker, rx)
}

/// What the still thread has drawn so far.
#[derive(Debug, Default)]
struct StillCounters {
    /// Pictures drawn (a whole still, or the picture over a kept background).
    pictures: AtomicU64,
    /// Blurred backgrounds drawn for the cache.
    backgrounds: AtomicU64,
}

/// How a still keeps the blurred background of its frame (REQ-223).
struct KeptBackground {
    /// The file (in the still folder) that holds the background.
    name: String,
    /// The picture drawn over the kept background.
    picture_args: Vec<OsString>,
    /// Makes the background alone (the raw frame on stdout).
    make_args: Vec<OsString>,
}

/// A still frame to render.
struct StillRequest {
    generation: u64,
    args: Vec<OsString>,
    /// With a blurred fill: the kept background and the way to use it.
    background: Option<KeptBackground>,
    subtitles: Option<String>,
    command_files: Vec<(String, String)>,
    lut_files: Vec<Arc<crate::lut::Lut>>,
    mask_files: Vec<crate::vignette::MaskFiles>,
    geometry: Geometry,
    at: Micros,
    key: FrameKey,
}

/// The render in progress: its cancel flag and (once started) its process.
type Running = (Arc<AtomicBool>, Option<Arc<Mutex<Box<dyn Process>>>>);

/// Latest-only mailbox between the UI and the still-frame thread.
#[derive(Default)]
struct Mailbox {
    slot: Mutex<Option<StillRequest>>,
    cv: Condvar,
    latest: AtomicU64,
    quit: AtomicBool,
    running: Mutex<Option<Running>>,
}

impl Mailbox {
    fn post(&self, req: StillRequest) {
        self.latest.store(req.generation, Ordering::SeqCst);
        self.post_cancel();
        if let Ok(mut s) = self.slot.lock() {
            *s = Some(req);
        }
        self.cv.notify_all();
    }

    fn take(&self) -> Option<StillRequest> {
        let mut s = self.slot.lock().ok()?;
        loop {
            if self.quit.load(Ordering::SeqCst) {
                return None;
            }
            if let Some(r) = s.take() {
                return Some(r);
            }
            s = self.cv.wait(s).ok()?;
        }
    }

    fn shutdown(&self) {
        self.quit.store(true, Ordering::SeqCst);
        self.post_cancel();
        self.cv.notify_all();
    }

    /// Stops the render in progress: it is obsolete.
    fn post_cancel(&self) {
        let running = self.running.lock().ok().and_then(|mut r| r.take());
        if let Some((flag, process)) = running {
            flag.store(true, Ordering::SeqCst);
            if let Some(p) = process
                && let Ok(mut p) = p.lock()
            {
                p.kill();
            }
        }
    }
}

/// Result of a still render.
/// `None` when the render failed (so the request is not considered in flight forever).
type StillResult = (u64, FrameKey, Option<Frame>);

/// Renders one still: `None` when it failed or was cancelled.
fn render_still(
    mailbox: &Mailbox,
    config: &PreviewConfig,
    cwd: &std::path::Path,
    counters: &StillCounters,
    req: &StillRequest,
) -> Option<Frame> {
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut r) = mailbox.running.lock() {
        *r = Some((Arc::clone(&cancel), None));
    }
    if let Some(doc) = &req.subtitles {
        write_subtitles(cwd, doc).ok()?;
    }
    render::write_command_files(cwd, &req.command_files, &req.lut_files, &req.mask_files).ok()?;
    let runner = config.runner.cancellable(Arc::clone(&cancel));
    // a blurred background that did not change is not drawn again (REQ-223); a render that
    // does not work out falls back to the whole picture
    if let Some(kept) = &req.background
        && let Some(frame) =
            render_with_kept_background(mailbox, &runner, config, cwd, counters, req, kept, &cancel)
    {
        return Some(frame);
    }
    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    counters.pictures.fetch_add(1, Ordering::SeqCst);
    run_still(mailbox, &runner, config, cwd, &req.args, req, &cancel)
}

/// The still drawn over the background kept in its file, making the background first when
/// the file is not there.
#[allow(clippy::too_many_arguments)]
fn render_with_kept_background(
    mailbox: &Mailbox,
    runner: &dyn Runner,
    config: &PreviewConfig,
    cwd: &std::path::Path,
    counters: &StillCounters,
    req: &StillRequest,
    kept: &KeptBackground,
    cancel: &Arc<AtomicBool>,
) -> Option<Frame> {
    let file = cwd.join(&kept.name);
    let bytes = req.geometry.width as u64 * req.geometry.height as u64 * 4;
    let there = |f: &std::path::Path| std::fs::metadata(f).is_ok_and(|m| m.len() == bytes);
    if !there(&file) {
        counters.backgrounds.fetch_add(1, Ordering::SeqCst);
        let bg = run_still(mailbox, runner, config, cwd, &kept.make_args, req, cancel)?;
        // one background at a time: the older ones go
        if let Ok(rd) = std::fs::read_dir(cwd) {
            for e in rd.flatten() {
                let n = e.file_name();
                if n.to_string_lossy().starts_with("bg-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let partial = cwd.join(format!("{}.partial", kept.name));
        std::fs::write(&partial, &bg.rgba).ok()?;
        std::fs::rename(&partial, &file).ok()?;
    }
    if !there(&file) || cancel.load(Ordering::SeqCst) {
        return None;
    }
    counters.pictures.fetch_add(1, Ordering::SeqCst);
    run_still(
        mailbox,
        runner,
        config,
        cwd,
        &kept.picture_args,
        req,
        cancel,
    )
}

/// Runs one still render and reads its frame.
fn run_still(
    mailbox: &Mailbox,
    runner: &dyn Runner,
    config: &PreviewConfig,
    cwd: &std::path::Path,
    args: &[OsString],
    req: &StillRequest,
    cancel: &Arc<AtomicBool>,
) -> Option<Frame> {
    let mut p = runner.spawn_in(&config.ffmpeg, args, Some(cwd)).ok()?;
    let stdout = p.take_stdout();
    let p = Arc::new(Mutex::new(p));
    if let Ok(mut r) = mailbox.running.lock() {
        match r.as_mut() {
            // a newer request may have arrived meanwhile
            Some((flag, slot)) if Arc::ptr_eq(flag, cancel) => *slot = Some(Arc::clone(&p)),
            _ => cancel.store(true, Ordering::SeqCst),
        }
    }
    let g = req.geometry;
    let mut buf = vec![0u8; g.width as usize * g.height as usize * 4];
    let ok = !cancel.load(Ordering::SeqCst)
        && stdout.is_some_and(|mut s| s.read_exact(&mut buf).is_ok())
        && !cancel.load(Ordering::SeqCst);
    if let Ok(mut p) = p.lock() {
        p.kill();
    }
    ok.then_some(Frame {
        pts: req.at,
        width: g.width,
        height: g.height,
        rgba: buf,
    })
}

fn still_thread(
    mailbox: Arc<Mailbox>,
    config: PreviewConfig,
    cwd: PathBuf,
    renders: Arc<StillCounters>,
    out: Sender<StillResult>,
) {
    while let Some(req) = mailbox.take() {
        if req.generation != mailbox.latest.load(Ordering::SeqCst) {
            continue;
        }
        let frame = render_still(&mailbox, &config, &cwd, &renders, &req);
        if out.send((req.generation, req.key, frame)).is_err() {
            return;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    Paused,
    Playing,
}

/// Everything the preview needs to start ffmpeg.
#[derive(Clone)]
pub struct PreviewConfig {
    /// Preview-priority runner.
    pub runner: Limited,
    pub ffmpeg: PathBuf,
    pub version: FfVersion,
    pub encoders: std::collections::BTreeSet<String>,
}

/// A still frame waiting for the quiet period to end.
struct Wanted {
    request: StillRequest,
    due: Instant,
}

/// The preview player.
pub struct Preview {
    config: Option<PreviewConfig>,
    sink: Box<dyn AudioSink>,
    state: PlayState,
    /// Timeline position where the current run started (or the paused position).
    start: Micros,
    wall_origin: Instant,
    /// How long the last launch waited for the ambisonic pre-pass (REQ-273): the wall clock
    /// of the run starts after it.
    prepass: Duration,
    end: Micros,
    playback: Option<(Worker, Receiver<Frame>)>,
    audio: Option<Arc<AudioBuffer>>,
    errors: (Sender<String>, Receiver<String>),
    /// A decoded frame that is not due yet.
    pending: Option<Frame>,
    // still frames
    mailbox: Arc<Mailbox>,
    stills: Option<Receiver<StillResult>>,
    renders: Arc<StillCounters>,
    /// The generation whose result may be shown (older results are stale and dropped).
    generation: u64,
    /// Last generation handed out (never reused, so a dropped request cannot be confused
    /// with a newer one).
    issued: u64,
    wanted: Option<Wanted>,
    shown_key: Option<FrameKey>,
    /// The render in flight: its key and generation (REQ-144).
    posted: Option<(FrameKey, u64)>,
    scratch: Option<tempfile::TempDir>,
    /// Use proxies when ready.
    pub proxies: bool,
    /// Pictures are made at half the size while the camera is being dragged (REQ-267).
    draft: bool,
    pub error: Option<String>,
    /// The video hardware decoder of each format (empty: the normal decoder; REQ-214).
    decoders: HashMap<Codec, Decoder>,
    /// A run with the hardware decoder failed: the app restarts at the playhead.
    hw_fallback: bool,
    /// Runs that fell back to the normal decoder.
    pub hw_fallbacks: u32,
}

/// Half of each side, even, at least 2: the picture made while a 360 camera is dragged.
pub fn draft_geometry(g: &render::Geometry) -> render::Geometry {
    render::Geometry {
        width: ((g.width / 2) & !1).max(2),
        height: ((g.height / 2) & !1).max(2),
        fps: g.fps,
    }
}

impl Preview {
    /// Pictures at half the size (REQ-267) while a camera is dragged, full size otherwise.
    pub fn set_draft(&mut self, on: bool) {
        self.draft = on;
    }

    pub fn is_draft(&self) -> bool {
        self.draft
    }

    pub fn new(config: Option<PreviewConfig>, sink: Box<dyn AudioSink>) -> Preview {
        // Private (0700): it holds the project's subtitle text.
        let scratch = tempfile::Builder::new()
            .prefix("videolore-preview-")
            .tempdir()
            .ok()
            .filter(|d| crate::base::private::private_dir(d.path()).is_ok());
        let mailbox = Arc::new(Mailbox::default());
        let renders = Arc::new(StillCounters::default());
        let stills = match (&config, &scratch) {
            (Some(cfg), Some(dir)) => {
                let cwd = dir.path().join("still");
                let _ = std::fs::create_dir_all(&cwd);
                let (tx, rx) = channel();
                let (m, c, r) = (Arc::clone(&mailbox), cfg.clone(), Arc::clone(&renders));
                std::thread::spawn(move || still_thread(m, c, cwd, r, tx));
                Some(rx)
            }
            _ => None,
        };
        Preview {
            config,
            sink,
            state: PlayState::Paused,
            start: Micros::ZERO,
            wall_origin: Instant::now(),
            prepass: Duration::ZERO,
            end: Micros::ZERO,
            playback: None,
            audio: None,
            errors: channel(),
            pending: None,
            mailbox,
            stills,
            renders,
            generation: 0,
            issued: 0,
            wanted: None,
            shown_key: None,
            posted: None,
            scratch,
            proxies: true,
            draft: false,
            error: None,
            decoders: HashMap::new(),
            hw_fallback: false,
            hw_fallbacks: 0,
        }
    }

    /// The hardware decoders playback uses (REQ-214): the app gives them with Export:
    /// Faster and an empty map with Best quality, where no hardware decoding runs.
    pub fn set_decoders(&mut self, decoders: HashMap<Codec, Decoder>) {
        self.decoders = decoders;
    }

    /// True once after a run with a hardware decoder failed: the decoders are dropped and
    /// the caller starts the playback again at the playhead (the last picture stays on
    /// screen, REQ-144). No message is shown.
    pub fn take_hw_fallback(&mut self) -> bool {
        std::mem::take(&mut self.hw_fallback)
    }

    /// Whether a run would decode with hardware now.
    pub fn uses_hw_decoding(&self) -> bool {
        !self.decoders.is_empty()
    }

    pub fn state(&self) -> PlayState {
        self.state
    }

    pub fn is_playing(&self) -> bool {
        self.state == PlayState::Playing
    }

    /// Still frames actually rendered so far (spawned ffmpeg runs).
    pub fn still_renders(&self) -> u64 {
        self.renders.pictures.load(Ordering::SeqCst)
    }

    /// Blurred backgrounds drawn for the cache so far (REQ-223): a change of Scale, Move or
    /// keyframes draws the picture again but not the background.
    pub fn background_renders(&self) -> u64 {
        self.renders.backgrounds.load(Ordering::SeqCst)
    }

    /// True while something is about to change on screen (repaint soon).
    pub fn busy(&self) -> bool {
        self.is_playing() || self.wanted.is_some() || self.posted.is_some()
    }

    fn source(&self) -> Source {
        Source::Preview {
            proxies: self.proxies,
        }
    }

    /// The folders the preview's ffmpeg runs in (a LUT copy is written into each, REQ-312).
    pub fn work_dirs(&self) -> Vec<PathBuf> {
        vec![self.dir("play"), self.dir("still")]
    }

    fn dir(&self, sub: &str) -> PathBuf {
        let d = self
            .scratch
            .as_ref()
            .map(|d| d.path().to_path_buf())
            .unwrap_or_else(std::env::temp_dir)
            .join(sub);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    /// Current playback position (wall clock, pauses excluded).
    pub fn position(&self, now: Instant) -> Micros {
        if self.state == PlayState::Paused {
            return self.start;
        }
        let elapsed = Micros(now.saturating_duration_since(self.wall_origin).as_micros() as i64);
        (self.start + elapsed).min(self.end)
    }

    fn stop_workers(&mut self) {
        self.sink.stop();
        self.playback = None;
        self.audio = None;
        self.pending = None;
    }

    /// Turns the ambisonic sound of the clips from `from` on by their cameras into the play
    /// folder, where the audio graph reads it (REQ-273). The files of earlier camera paths
    /// are removed. The preview waits for it; [`Self::prepass`] says how long.
    fn prepare_spatial(
        &mut self,
        cfg: &PreviewConfig,
        cwd: &std::path::Path,
        project: &Project,
        from: Micros,
        src: Source,
    ) -> Result<(), String> {
        let jobs = render::preview_spatial(project, from, src)?;
        let keep: Vec<String> = jobs.iter().map(|j| j.wav_name()).collect();
        if let Ok(rd) = std::fs::read_dir(cwd) {
            for e in rd.filter_map(Result::ok) {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("spatial-") && !keep.contains(&name) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let started = Instant::now();
        let never = AtomicBool::new(false);
        for j in &jobs {
            crate::spatial::prepare(&cfg.runner, &cfg.ffmpeg, cwd, j, &never)
                .map_err(|e| format!("The sound could not be turned with the camera: {e}"))?;
        }
        if !jobs.is_empty() {
            self.prepass = started.elapsed();
        }
        Ok(())
    }

    fn launch(&mut self, project: &Project, from: Micros) -> Result<(), String> {
        self.stop_workers();
        self.error = None;
        self.prepass = Duration::ZERO;
        let cfg = self.config.clone().ok_or("ffmpeg is not available")?;
        let eg = render::output_geometry(project, &cfg.encoders).map_err(|e| e.to_string())?;
        let cwd = self.dir("play");
        let src = self.source();
        let v =
            render::preview_video_args(project, from, &eg, cfg.version, &cwd.join("v.txt"), src)?;
        if let Some(doc) = &v.subtitles {
            write_subtitles(&cwd, doc).map_err(|e| e.to_string())?;
        }
        render::write_command_files(&cwd, &v.command_files, &v.lut_files, &v.mask_files)
            .map_err(|e| e.to_string())?;
        self.prepare_spatial(&cfg, &cwd, project, from, src)?;
        let (rate, ch) = self.sink.format();
        let aargs = render::preview_audio_args(
            project,
            from,
            rate,
            ch,
            cfg.version,
            &cwd.join("a.txt"),
            src,
        )?;
        let buf = Arc::new(AudioBuffer::new(ch));
        let audio = if self.sink.play(Arc::clone(&buf)) {
            self.audio = Some(Arc::clone(&buf));
            Some((aargs, buf))
        } else {
            self.sink.stop();
            None
        };
        let hw = !self.decoders.is_empty();
        let video = if hw {
            let known = input_codecs(project, src);
            hwdec::apply(v.args, &self.decoders, &|f| known.get(f).copied())
        } else {
            v.args
        };
        let job = PlaybackJob {
            runner: cfg.runner,
            ffmpeg: cfg.ffmpeg,
            cwd,
            video,
            audio,
            geometry: eg.preview(),
            from,
            hw,
        };
        self.playback = Some(start_playback(job, self.errors.0.clone()));
        Ok(())
    }

    /// Starts playing from `from`.
    pub fn play(&mut self, project: &Project, from: Micros, now: Instant) -> Result<(), String> {
        self.end = project.timeline.duration();
        let from = if from >= self.end { Micros::ZERO } else { from };
        self.start = from;
        self.wall_origin = now;
        self.state = PlayState::Playing;
        self.supersede();
        let r = self.launch(project, from);
        // the wait for the turned sound is not part of the playing time
        self.wall_origin = now + self.prepass;
        if let Err(e) = &r {
            self.state = PlayState::Paused;
            self.error = Some(e.clone());
        }
        r
    }

    /// Plays the sound of an audio file alone, with no picture (REQ-412): the same buffer,
    /// device, clock and drift correction as a video's sound. The last `window` frames
    /// played can be read with [`Preview::heard`].
    pub fn play_sound(
        &mut self,
        file: &std::path::Path,
        from: Micros,
        end: Micros,
        volume: u8,
        window: usize,
        now: Instant,
    ) -> Result<(), String> {
        let Some(cfg) = self.config.clone() else {
            return Err("ffmpeg is not available".into());
        };
        self.end = end;
        let from = if from >= end { Micros::ZERO } else { from };
        self.start = from;
        self.wall_origin = now;
        self.state = PlayState::Playing;
        self.supersede();
        self.stop_workers();
        self.prepass = Duration::ZERO;
        self.error = None;
        let (rate, ch) = self.sink.format();
        let buf = Arc::new(AudioBuffer::keeping(ch, window));
        if !self.sink.play(Arc::clone(&buf)) {
            self.sink.stop();
            return Ok(());
        }
        self.audio = Some(Arc::clone(&buf));
        let args = render::audio_file_args(file, from, rate, ch, volume);
        self.playback = Some(start_sound(
            cfg.runner,
            cfg.ffmpeg,
            args,
            buf,
            self.errors.0.clone(),
        ));
        Ok(())
    }

    /// The sound played last, one channel, and its sample rate; `None` while no sound is
    /// playing.
    pub fn heard(&self) -> Option<(Vec<i16>, u32)> {
        let buf = self.audio.as_ref()?;
        Some((buf.heard(), self.sink.format().0))
    }

    /// Moves a paused sound-only preview: there is no picture to ask for.
    pub fn move_sound(&mut self, to: Micros, end: Micros) {
        self.end = end;
        self.start = to.clamp(Micros::ZERO, end);
    }

    /// Pauses at the current position.
    pub fn pause(&mut self, now: Instant) {
        self.start = self.position(now);
        self.state = PlayState::Paused;
        self.stop_workers();
    }

    /// Moves to `to`: restarts playback there, or asks for the still frame when paused.
    pub fn seek(&mut self, project: &Project, to: Micros, now: Instant) -> Result<(), String> {
        let to = to.clamp(Micros::ZERO, project.timeline.duration());
        if self.is_playing() {
            return self.play(project, to, now);
        }
        self.start = to;
        self.end = project.timeline.duration();
        self.request_still(project, to, now)
    }

    /// Stops playback (e.g. after an edit) keeping the position.
    pub fn invalidate(&mut self, now: Instant) {
        self.pause(now);
    }

    /// Asks for the picture at `at` (paused). Nothing happens when the picture would be the
    /// one already shown or already requested; otherwise it is rendered after
    /// [`STILL_DEBOUNCE`] without newer requests.
    pub fn request_still(
        &mut self,
        project: &Project,
        at: Micros,
        now: Instant,
    ) -> Result<(), String> {
        self.start = at;
        self.end = project.timeline.duration();
        let Some(cfg) = self.config.clone() else {
            let e = "ffmpeg is not available".to_string();
            self.error = Some(e.clone());
            return Err(e);
        };
        let Ok(eg) = render::output_geometry(project, &cfg.encoders) else {
            self.wanted = None;
            return Ok(());
        };
        let eg = if self.draft { draft_geometry(&eg) } else { eg };
        let src = self.source();
        let Some(key) = render::frame_key(project, at, src, &eg) else {
            self.wanted = None;
            return Ok(());
        };
        // One rule (REQ-144): the newest request owns the screen. A request for the render in
        // flight keeps it; a request for the picture already shown makes every other render
        // obsolete; anything else supersedes what is posted or waiting.
        if let Some((k, g)) = &self.posted
            && *k == key
        {
            self.wanted = None;
            self.generation = *g;
            return Ok(());
        }
        if self.shown_key.as_ref() == Some(&key) {
            self.supersede();
            self.shown_key = Some(key);
            self.mailbox.post_cancel();
            return Ok(());
        }
        let script = self.dir("still").join("g.txt");
        let r = render::still_args(project, at, &eg, cfg.version, &script, src);
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                self.error = Some(e.clone());
                return Err(e);
            }
        };
        let background = self.kept_background(project, at, &eg, &cfg, src, &key);
        self.error = None;
        self.wanted = None;
        self.posted = None;
        self.issued += 1;
        self.generation = self.issued;
        self.wanted = Some(Wanted {
            request: StillRequest {
                generation: self.generation,
                args: r.args,
                background,
                subtitles: r.subtitles,
                command_files: r.command_files,
                lut_files: r.lut_files,
                mask_files: r.mask_files,
                geometry: eg.preview(),
                at,
                key,
            },
            due: now + STILL_DEBOUNCE,
        });
        Ok(())
    }

    /// The way to keep the blurred background of the still at `at` (REQ-223): `None` when
    /// the picture has no blurred fill that can be kept.
    fn kept_background(
        &self,
        project: &Project,
        at: Micros,
        eg: &Geometry,
        cfg: &PreviewConfig,
        src: Source,
        key: &FrameKey,
    ) -> Option<KeptBackground> {
        let name = key.background_name()?;
        let dir = self.dir("still");
        let raw = dir.join(&name);
        let args = |bg, script: &str, raw: Option<&std::path::Path>| {
            render::still_args_bg(
                project,
                at,
                eg,
                cfg.version,
                &dir.join(script),
                src,
                bg,
                raw,
            )
            .ok()
            .map(|r| r.args)
        };
        Some(KeptBackground {
            picture_args: args(render::Background::Cached(0), "gc.txt", Some(&raw))?,
            make_args: args(render::Background::Only, "gb.txt", None)?,
            name,
        })
    }

    /// The picture of `project` at `at` at the preview size, drawn apart from the one on
    /// screen: the work is returned to be run on another thread.
    pub fn grab(
        &self,
        project: &Project,
        at: Micros,
    ) -> Result<impl FnOnce() -> Result<Frame, String> + Send + 'static, String> {
        let cfg = self.config.clone().ok_or("ffmpeg is not available")?;
        let eg = render::output_geometry(project, &cfg.encoders).map_err(|e| e.to_string())?;
        let dir = tempfile::Builder::new()
            .prefix("videolore-grab-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        crate::base::private::private_dir(dir.path()).map_err(|e| e.to_string())?;
        let script = dir.path().join("g.txt");
        let r = render::still_args(project, at, &eg, cfg.version, &script, self.source())?;
        let g = eg.preview();
        Ok(move || {
            let failed = |e: std::io::Error| format!("The picture could not be made: {e}");
            if let Some(doc) = &r.subtitles {
                write_subtitles(dir.path(), doc).map_err(|e| e.to_string())?;
            }
            render::write_command_files(dir.path(), &r.command_files, &r.lut_files, &r.mask_files)
                .map_err(failed)?;
            let mut process = cfg
                .runner
                .spawn_in(&cfg.ffmpeg, &r.args, Some(dir.path()))
                .map_err(failed)?;
            let mut rgba = vec![0u8; g.width as usize * g.height as usize * 4];
            let read = process
                .take_stdout()
                .ok_or_else(|| "The picture could not be made".to_string())
                .and_then(|mut s| s.read_exact(&mut rgba).map_err(failed));
            process.kill();
            read.map(|()| Frame {
                pts: at,
                width: g.width,
                height: g.height,
                rgba,
            })
        })
    }

    /// Forgets the shown picture (the next request renders even if the key is the same).
    pub fn forget_frame(&mut self) {
        self.supersede();
    }

    /// Makes every render requested so far obsolete and forgets the shown picture.
    fn supersede(&mut self) {
        self.issued += 1;
        self.generation = self.issued;
        self.shown_key = None;
        self.posted = None;
        self.wanted = None;
    }

    fn poll_stills(&mut self, now: Instant) -> Option<Frame> {
        if let Some(w) = self.wanted.take() {
            if now >= w.due {
                self.posted = Some((w.request.key.clone(), w.request.generation));
                self.mailbox.post(w.request);
            } else {
                self.wanted = Some(w);
            }
        }
        let mut shown = None;
        if let Some(rx) = &self.stills {
            for (generation, key, frame) in rx.try_iter() {
                if generation == self.generation && !self.is_playing() {
                    self.posted = None;
                    if let Some(frame) = frame {
                        self.shown_key = Some(key);
                        shown = Some(frame);
                    }
                }
            }
        }
        shown
    }

    fn sound_only(&self) -> bool {
        self.audio.as_ref().is_some_and(|a| a.keep > 0)
    }

    /// Returns the frame to show now, if a newer one is due. Keeps the audio in sync with
    /// the wall clock and detects the end of playback.
    pub fn poll(&mut self, now: Instant) -> Option<Frame> {
        if let Ok(e) = self.errors.1.try_recv() {
            if e == HW_DECODE_FAILED {
                self.decoders.clear();
                self.hw_fallback = true;
                self.hw_fallbacks += 1;
            } else {
                self.error = Some(e);
                if self.is_playing() {
                    self.pause(now);
                }
            }
        }
        if self.hw_fallback {
            return None;
        }
        if !self.is_playing() {
            return self.poll_stills(now);
        }
        let pos = self.position(now);
        if let Some(buf) = &self.audio {
            let rate = self.sink.format().0;
            let wall = ((pos - self.start).0.max(0) as u128 * u128::from(rate) / 1_000_000) as u64;
            buf.correct(audio_correction(buf.position_frames(), wall, rate));
        }
        let mut shown = None;
        if let Some(f) = self.pending.take() {
            if f.pts <= pos {
                shown = Some(f);
            } else {
                self.pending = Some(f);
                return None;
            }
        }
        let mut ended = false;
        if let Some((_, rx)) = &self.playback {
            loop {
                match rx.try_recv() {
                    Ok(f) if f.pts <= pos => shown = Some(f),
                    Ok(f) => {
                        self.pending = Some(f);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended = true;
                        break;
                    }
                }
            }
        }
        // a sound alone has no frames: its channel is only held open by the worker
        if ended && self.sound_only() && pos < self.end {
            ended = false;
        }
        if ended || pos >= self.end {
            self.start = self.end;
            self.state = PlayState::Paused;
            self.stop_workers();
        }
        shown
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.mailbox.shutdown();
    }
}

#[cfg(test)]
mod tests;
