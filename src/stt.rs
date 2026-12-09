// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Speech-to-text subtitles, fully offline once the model is installed.
//!
//! For each file used on the timeline that has sound, ffmpeg extracts the audio as 16 kHz
//! mono float (one background ffmpeg slot, released when extraction ends). The audio is then
//! read in 120 s chunks (memory stays bounded) and given to a [`Transcriber`], which returns
//! timed words. The language is detected on the first chunk unless the user chose it.
//! Words are grouped into lines at pauses and length limits, in source time.
//!
//! The speech model (whisper.cpp `ggml-tiny-q5_1.bin`, MIT) is downloaded once, only after
//! the user's consent, from a pinned URL and checked by size and SHA-256 before use; a local
//! copy of the same file can be used instead. This download is the only network access of
//! the application. The real engine ([`whisper`]) and downloader ([`download`]) are compiled
//! only with the `stt` feature; everything else is tested with fakes.

use crate::base::language::iso639_2_to_1;
use crate::base::names::SPEECH_MODEL_FILES;
use crate::ffmpeg::{Runner, argv, file_arg};
use crate::media::MediaId;
use crate::settings::SubtitleQuality;
use crate::subtitles::{NewLine, Word};
use crate::time::Micros;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// Where every built-in speech recognition file comes from (pinned whisper.cpp commit).
pub const MODEL_BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/";
pub const MODEL_LICENCE: &str = "MIT";
pub const MODEL_SOURCE: &str = "https://huggingface.co/ggerganov/whisper.cpp";

/// One downloadable speech recognition file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub level: SubtitleQuality,
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// The built-in table: Fast = whisper tiny (q5_1), Balanced = small (q5_1), Most accurate =
/// large-v3-turbo (q5_0). Sizes and SHA-256 checked against the pinned commit.
pub fn builtin_models() -> [ModelSpec; 3] {
    let spec = |level, file: &str, size, sha256: &str| ModelSpec {
        level,
        file: file.to_string(),
        url: format!("{MODEL_BASE_URL}{file}"),
        size,
        sha256: sha256.to_string(),
    };
    [
        spec(
            SubtitleQuality::Fast,
            SPEECH_MODEL_FILES[0],
            32_152_673,
            "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
        ),
        spec(
            SubtitleQuality::Balanced,
            SPEECH_MODEL_FILES[1],
            190_085_487,
            "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        ),
        spec(
            SubtitleQuality::MostAccurate,
            SPEECH_MODEL_FILES[2],
            574_041_195,
            "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        ),
    ]
}

/// The Fast file (the one of videolore 0.2.x).
pub const MODEL_FILE: &str = SPEECH_MODEL_FILES[0];

/// Sample rate the speech model expects.
pub const SAMPLE_RATE: u32 = 16_000;
/// Audio each piece of the recognition owns: the words that start in it are the piece's.
pub const CHUNK: Micros = Micros(120_000_000);
/// Audio read beyond each end of a piece, so that a word cut by the boundary is heard whole
/// by the piece that owns its start (REQ-178; words are shorter than this).
pub const OVERLAP: Micros = Micros(2_000_000);
/// A pause longer than this starts a new line.
pub const LINE_PAUSE: Micros = Micros(600_000);
/// Longest line, in words and characters.
pub const MAX_LINE_WORDS: usize = 7;
pub const MAX_LINE_CHARS: usize = 42;

#[derive(Debug, thiserror::Error, PartialEq, Eq, Clone)]
pub enum SttError {
    #[error("subtitle generation is not available in this build of videolore")]
    NotAvailable,
    #[error("the speech model is not usable: {0}")]
    Model(String),
    #[error("the speech model could not be downloaded: {0}")]
    Download(String),
    #[error("could not read the audio of '{0}'")]
    Extraction(String),
    #[error("could not read the subtitles inside '{0}'")]
    Track(String),
    #[error("speech recognition failed: {0}")]
    Transcription(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Io(String),
}

/// What a negative return code of whisper.cpp's `whisper_full_with_state` means (whisper.cpp
/// as vendored by whisper-rs-sys 0.15; whisper-rs only reports "generic error <code>").
pub fn whisper_full_error(code: i32) -> String {
    let what = match code {
        -1 | -2 => "the audio could not be turned into a spectrogram",
        -3 => "the language could not be detected",
        -4 => "too many decoders were requested",
        -5 => "the audio context is larger than the model allows",
        -6 => "the audio encoder failed or was interrupted",
        -7 => "there was not enough memory for the decoder cache",
        -8 | -9 => "the text decoder failed or was interrupted",
        _ => "unexpected error",
    };
    format!("{what} (whisper.cpp code {code})")
}

fn io_err(e: io::Error) -> SttError {
    SttError::Io(e.to_string())
}

/// What the model heard in a chunk. Word times include the chunk offset.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    pub language: Option<String>,
    pub words: Vec<Word>,
}

/// A speech recogniser.
pub trait Transcriber: Send {
    /// Recognises `pcm` (16 kHz mono) that starts at source time `offset`. `language` is
    /// `None` to detect it.
    fn transcribe(
        &mut self,
        pcm: &[f32],
        offset: Micros,
        language: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Transcript, SttError>;
}

/// Downloads a URL into `out`, reporting bytes received. More than `max_bytes` is an error.
pub trait ModelFetcher: Send + Sync {
    fn fetch(
        &self,
        url: &str,
        max_bytes: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
        cancel: &AtomicBool,
    ) -> Result<(), SttError>;
}

/// Loads a transcriber for a model file with `threads` threads.
pub type TranscriberFactory =
    Arc<dyn Fn(&Path, usize) -> Result<Box<dyn Transcriber>, SttError> + Send + Sync>;

/// True when this build can generate subtitles.
pub fn available() -> bool {
    cfg!(feature = "stt")
}

/// The real transcriber (whisper.cpp), or an error in builds without `stt`.
pub fn default_factory() -> TranscriberFactory {
    Arc::new(|_model: &Path, _threads: usize| {
        #[cfg(feature = "stt")]
        {
            whisper::WhisperTranscriber::load(_model, _threads)
                .map(|t| Box::new(t) as Box<dyn Transcriber>)
        }
        #[cfg(not(feature = "stt"))]
        {
            Err(SttError::NotAvailable)
        }
    })
}

/// The real downloader (HTTPS only), when built with `stt`.
pub fn default_fetcher() -> Option<Arc<dyn ModelFetcher>> {
    #[cfg(feature = "stt")]
    {
        Some(Arc::new(download::UreqFetcher))
    }
    #[cfg(not(feature = "stt"))]
    {
        None
    }
}

/// Lower-case hex SHA-256 of a file.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Message shown when the disk is full during a download.
pub const DISK_FULL: &str = "Not enough free disk space";

fn download_io(e: io::Error) -> SttError {
    if e.kind() == io::ErrorKind::StorageFull {
        SttError::Download(DISK_FULL.into())
    } else {
        io_err(e)
    }
}

/// Files whose SHA-256 was already checked in this session (path, size, modification time):
/// the check before each use is then only a size comparison.
static VERIFIED: Mutex<Vec<FileIdentity>> = Mutex::new(Vec::new());

/// A file as checked: path, size, modification time and the digest it matched.
type FileIdentity = (PathBuf, u64, Option<SystemTime>, String);

fn identity(file: &Path, sha256: &str) -> io::Result<FileIdentity> {
    let m = std::fs::metadata(file)?;
    Ok((
        file.to_path_buf(),
        m.len(),
        m.modified().ok(),
        sha256.to_string(),
    ))
}

/// Checks size and SHA-256 of `file` against `spec`.
pub fn verify_file(spec: &ModelSpec, file: &Path) -> Result<(), SttError> {
    let len = std::fs::metadata(file).map_err(io_err)?.len();
    if len != spec.size {
        return Err(SttError::Model(format!(
            "expected {} bytes, found {len}",
            spec.size
        )));
    }
    if sha256_file(file).map_err(io_err)? != spec.sha256 {
        return Err(SttError::Model("the file's checksum does not match".into()));
    }
    Ok(())
}

/// Like [`verify_file`], but the checksum is computed only once per session for an
/// unchanged file.
pub fn verify_cached(spec: &ModelSpec, file: &Path) -> Result<(), SttError> {
    let id = identity(file, &spec.sha256).map_err(io_err)?;
    let known = VERIFIED.lock().map(|v| v.contains(&id)).unwrap_or(false);
    if known && id.1 == spec.size {
        return Ok(());
    }
    verify_file(spec, file)?;
    if let Ok(mut v) = VERIFIED.lock() {
        v.push(id);
    }
    Ok(())
}

/// Where the speech recognition files live (`<user data>/models`), one per level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelStore {
    pub dir: PathBuf,
    /// The files, in [`SubtitleQuality::ALL`] order (changeable for tests).
    pub specs: Vec<ModelSpec>,
    /// Root of the private work folders (crash cleanup of partial downloads).
    pub work_root: Option<PathBuf>,
}

impl ModelStore {
    pub fn new(dir: PathBuf) -> ModelStore {
        ModelStore {
            dir,
            specs: builtin_models().to_vec(),
            work_root: None,
        }
    }

    pub fn default_dir() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "videolore").map(|d| d.data_dir().join("models"))
    }

    pub fn spec(&self, level: SubtitleQuality) -> &ModelSpec {
        &self.specs[level.index()]
    }

    pub fn path(&self, level: SubtitleQuality) -> PathBuf {
        self.dir.join(&self.spec(level).file)
    }

    /// The file of `level` exists with the right size (the digest is checked before use).
    pub fn is_installed(&self, level: SubtitleQuality) -> bool {
        std::fs::metadata(self.path(level))
            .is_ok_and(|m| m.is_file() && m.len() == self.spec(level).size)
    }

    /// Checks size and SHA-256 of `file` against the file of `level`.
    pub fn verify(&self, level: SubtitleQuality, file: &Path) -> Result<(), SttError> {
        verify_file(self.spec(level), file)
    }

    fn part(&self, level: SubtitleQuality) -> PathBuf {
        self.dir.join(format!("{}.part", self.spec(level).file))
    }

    fn finish(&self, level: SubtitleQuality, part: &Path) -> Result<PathBuf, SttError> {
        if let Err(e) = self.verify(level, part) {
            let _ = std::fs::remove_file(part);
            return Err(e);
        }
        std::fs::rename(part, self.path(level)).map_err(io_err)?;
        Ok(self.path(level))
    }

    fn prepare(&self) -> Result<Option<crate::base::private::Work>, SttError> {
        if let Some(parent) = self.dir.parent() {
            crate::base::private::private_dir(parent).map_err(io_err)?;
        }
        crate::base::private::private_dir(&self.dir).map_err(io_err)?;
        match &self.work_root {
            Some(r) => crate::base::private::Work::new(r).map(Some).map_err(io_err),
            None => Ok(None),
        }
    }

    /// Downloads the file of `level` from its built-in HTTPS address (to `.part`, checked,
    /// then renamed). A failed, cancelled or wrong download leaves nothing behind.
    pub fn install_download(
        &self,
        level: SubtitleQuality,
        fetcher: &dyn ModelFetcher,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, SttError> {
        let spec = self.spec(level).clone();
        if !spec.url.starts_with("https://") {
            return Err(SttError::Download(
                "only HTTPS downloads are allowed".into(),
            ));
        }
        let work = self.prepare()?;
        let part = self.part(level);
        let mut f = crate::base::private::create_private_file(&part).map_err(io_err)?;
        if let Some(w) = &work {
            w.register(&part).map_err(io_err)?;
        }
        let size = spec.size as f32;
        let r = fetcher.fetch(
            &spec.url,
            spec.size + 1,
            &mut f,
            &mut |n| progress((n as f32 / size).min(1.0)),
            cancel,
        );
        let r = r.and_then(|()| f.sync_all().map_err(download_io));
        drop(f);
        if let Err(e) = r {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        self.finish(level, &part).map_err(|e| match e {
            SttError::Model(m) => SttError::Download(m),
            e => e,
        })
    }

    /// Copies a file chosen by the user (it must be the built-in file of `level`).
    pub fn install_local(&self, level: SubtitleQuality, file: &Path) -> Result<PathBuf, SttError> {
        self.verify(level, file)?;
        let work = self.prepare()?;
        let part = self.part(level);
        if let Some(w) = &work {
            w.register(&part).map_err(io_err)?;
        }
        let copied = (|| {
            let mut out = crate::base::private::create_private_file(&part)?;
            let mut src = std::fs::File::open(file)?;
            io::copy(&mut src, &mut out)?;
            out.sync_all()
        })();
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&part);
            return Err(download_io(e));
        }
        self.finish(level, &part)
    }

    /// Bytes on disk used by the downloaded speech recognition files.
    pub fn downloaded_bytes(&self) -> u64 {
        SubtitleQuality::ALL
            .iter()
            .filter_map(|l| std::fs::symlink_metadata(self.path(*l)).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    /// Deletes the downloaded files (and partial downloads) of every level; nothing else in
    /// the folder is touched. Returns the bytes freed.
    pub fn remove_downloaded(&self) -> u64 {
        let mut freed = 0;
        for l in SubtitleQuality::ALL {
            for p in [self.path(l), self.part(l)] {
                let Ok(m) = std::fs::symlink_metadata(&p) else {
                    continue;
                };
                if !m.is_dir() && std::fs::remove_file(&p).is_ok() && m.is_file() {
                    freed += m.len();
                }
            }
        }
        freed
    }
}

/// ffmpeg arguments extracting the audio track `track` (0 = the first) as 16 kHz mono f32
/// (video sound only: the music track is never part of it). With `range` only that part of
/// the source (`[from, to)`, source time) is read. The track number is videolore's own (REQ-339).
pub fn extraction_args(
    source: &Path,
    out: &Path,
    range: Option<(Micros, Micros)>,
    track: u8,
) -> Vec<OsString> {
    let mut a = argv([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-y",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    if let Some((from, to)) = range {
        a.extend(argv([
            "-ss".to_string(),
            from.ff(),
            "-t".to_string(),
            (to - from).max(Micros::ZERO).ff(),
        ]));
    }
    a.extend(argv(["-i"]));
    a.push(file_arg(source));
    a.extend(argv(["-map".to_string(), format!("0:a:{track}")]));
    a.extend(argv(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le"]));
    a.push(file_arg(out));
    a
}

/// File name of an extracted subtitle track inside the work folder.
pub const TRACK_FILE: &str = "track.srt";
/// Largest extracted subtitle track read.
pub const MAX_TRACK_BYTES: u64 = 16 * 1024 * 1024;

/// ffmpeg arguments converting the text subtitle track `ordinal` of `source` to SRT. The
/// track number comes from videolore's own count, never from the file.
pub fn track_args(source: &Path, ordinal: u8, out: &Path) -> Vec<OsString> {
    let mut a = argv([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-y",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ]);
    a.push(file_arg(source));
    a.extend(argv([
        "-map".to_string(),
        format!("0:s:{ordinal}"),
        "-c:s".to_string(),
        "srt".to_string(),
        "-f".to_string(),
        "srt".to_string(),
    ]));
    a.push(file_arg(out));
    a
}

/// Groups timed words into lines: a new line after a pause, or when the line is full.
pub fn words_to_lines(media: MediaId, words: &[Word]) -> Vec<NewLine> {
    let mut lines: Vec<NewLine> = Vec::new();
    for w in words.iter().filter(|w| !w.text.trim().is_empty()) {
        let text = w.text.trim();
        let start_new = match lines.last() {
            None => true,
            Some(l) => {
                w.start - l.end > LINE_PAUSE
                    || l.words.len() >= MAX_LINE_WORDS
                    || l.text.chars().count() + 1 + text.chars().count() > MAX_LINE_CHARS
            }
        };
        let word = Word {
            start: w.start,
            end: w.end.max(w.start + Micros(10_000)),
            text: text.to_string(),
        };
        if start_new {
            lines.push(NewLine {
                media,
                start: word.start,
                end: word.end,
                text: word.text.clone(),
                words: vec![word],
            });
        } else if let Some(l) = lines.last_mut() {
            l.end = l.end.max(word.end);
            l.text.push(' ');
            l.text.push_str(&word.text);
            l.words.push(word);
        }
    }
    lines
}

/// How the subtitles of one part of a source are made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Speech recognition (words grouped into lines).
    Recognise,
    /// The text of the file's subtitle track `track`, each word matched to the speech.
    Align { track: u8 },
    /// The text of the file's subtitle track `track`, words spread evenly (no recognition).
    Spread { track: u8 },
    /// The cues of an imported subtitle file (REQ-184): each line starts and ends at its
    /// first and last recognised word, found within a second of the cue.
    Retime { cues: Vec<crate::srt::Cue> },
}

/// One part of a source to make subtitles for.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeJob {
    pub media: MediaId,
    pub path: PathBuf,
    /// Source range `[from, to)`; `None` = the whole file.
    pub range: Option<(Micros, Micros)>,
    pub mode: Mode,
    /// Language code of the subtitle track used (as found in the file).
    pub track_language: Option<String>,
    /// The audio track the speech is taken from (REQ-339; 0 = the first).
    pub audio: u8,
}

impl RangeJob {
    fn needs_speech(&self) -> bool {
        !matches!(self.mode, Mode::Spread { .. })
    }
}

/// One subtitle creation.
#[derive(Debug, Clone)]
pub struct SttJob {
    /// The parts of the sources to process, in order.
    pub ranges: Vec<RangeJob>,
    /// Language chosen by the user, or `None` to detect it (or take the track's).
    pub language: Option<String>,
    pub ffmpeg: PathBuf,
    pub model: PathBuf,
    pub threads: usize,
    /// Root of the private work folder (extracted audio and subtitle tracks).
    pub work_root: PathBuf,
    /// When set, the model file is checked against it (size, SHA-256 once per session)
    /// before it is loaded.
    pub model_check: Option<ModelSpec>,
}

impl SttJob {
    /// True when some part needs speech recognition (and so the model).
    pub fn needs_model(&self) -> bool {
        self.ranges.iter().any(RangeJob::needs_speech)
    }

    /// True when some part matches a subtitle track to the speech.
    pub fn is_matching(&self) -> bool {
        self.ranges
            .iter()
            .any(|r| matches!(r.mode, Mode::Align { .. } | Mode::Retime { .. }))
    }
}

/// The new lines of one part of a source.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeResult {
    pub media: MediaId,
    pub range: Option<(Micros, Micros)>,
    pub lines: Vec<NewLine>,
}

/// What a finished creation produced.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SttResult {
    pub language: Option<String>,
    pub ranges: Vec<RangeResult>,
    /// Lines of subtitle tracks that could not be matched to the speech, and all the lines
    /// that were to be matched.
    pub unmatched: (usize, usize),
    /// Why speech recognition could not be used for matching (words spread evenly).
    pub fallback: Option<String>,
}

impl SttResult {
    /// Every new line.
    pub fn lines(&self) -> Vec<NewLine> {
        self.ranges
            .iter()
            .flat_map(|r| r.lines.iter().cloned())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SttEvent {
    Progress(f32),
    Done(SttResult),
    Failed(String),
    Cancelled,
}

/// Message after matching when some lines kept evenly spread words. When at least half of
/// the lines did (REQ-179), it adds that the video's subtitle text does not follow the
/// speech closely, so the word timing is approximate.
pub fn unmatched_message(unmatched: usize, total: usize) -> String {
    let mut m = format!(
        "{unmatched} of {total} lines could not be matched to the speech; their words are \
         spread evenly over the line"
    );
    if unmatched * 2 >= total {
        m.push_str(
            ". The video's subtitle text does not follow the speech closely, so the word \
             timing is approximate; the text is kept as it is",
        );
    }
    m
}

/// Reads the text subtitle track `ordinal` of `source` with `ffmpeg` (cues overlapping
/// `range`, kept inside it). Shared by the speech matching and by the video player.
pub fn read_track(
    ffmpeg: &Path,
    runner: &dyn Runner,
    work: &Path,
    source: &Path,
    ordinal: u8,
    range: Option<(Micros, Micros)>,
) -> Result<Vec<crate::srt::Cue>, SttError> {
    let name = crate::media::display_name(source);
    let file = work.join(TRACK_FILE);
    let failed = || SttError::Track(name.clone());
    let out = runner
        .run(ffmpeg, &track_args(source, ordinal, &file))
        .map_err(|e| match e.kind() {
            io::ErrorKind::Interrupted => SttError::Cancelled,
            _ => failed(),
        })?;
    if !out.success {
        return Err(failed());
    }
    let bytes = crate::base::io::read_limited(&file, MAX_TRACK_BYTES).map_err(|_| failed())?;
    let _ = std::fs::remove_file(&file);
    let cues = crate::srt::parse(&String::from_utf8_lossy(&bytes));
    Ok(cues_in(&cues, range))
}

/// The cues that overlap `range`, kept inside it.
pub fn cues_in(cues: &[crate::srt::Cue], range: Option<(Micros, Micros)>) -> Vec<crate::srt::Cue> {
    let Some((from, to)) = range else {
        return cues.to_vec();
    };
    cues.iter()
        .filter(|c| c.end > from && c.start < to)
        .map(|c| crate::srt::Cue {
            start: c.start.max(from),
            end: c.end.min(to),
            text: c.text.clone(),
        })
        .filter(|c| c.end > c.start)
        .collect()
}

/// Recognises the speech of one part of a source; word times are source times.
#[allow(clippy::too_many_arguments)]
fn recognise(
    job: &SttJob,
    runner: &dyn Runner,
    transcriber: &mut dyn Transcriber,
    work: &Path,
    r: &RangeJob,
    language: &mut Option<String>,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Word>, SttError> {
    recognise_with_level(
        job,
        runner,
        transcriber,
        work,
        r,
        language,
        cancel,
        progress,
        false,
    )
    .map(|(words, _)| words)
}

/// [`recognise`] that also gives the level of every 10 ms of the speech in dB (from the start
/// of the range) when `level` is set: what the speech regions of REQ-177 are made from. The
/// samples are the ones the recogniser already has (no second decode); only the part each piece
/// owns is measured, so the levels are in time order and none is counted twice.
#[allow(clippy::too_many_arguments)]
fn recognise_with_level(
    job: &SttJob,
    runner: &dyn Runner,
    transcriber: &mut dyn Transcriber,
    work: &Path,
    r: &RangeJob,
    language: &mut Option<String>,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(f32),
    level: bool,
) -> Result<(Vec<Word>, Vec<f32>), SttError> {
    let audio = work.join("audio.f32");
    let name = crate::media::display_name(&r.path);
    let out = runner
        .run(
            &job.ffmpeg,
            &extraction_args(&r.path, &audio, r.range, r.audio),
        )
        .map_err(|e| match e.kind() {
            io::ErrorKind::Interrupted => SttError::Cancelled,
            _ => SttError::Extraction(name.clone()),
        })?;
    if !out.success {
        return Err(SttError::Extraction(name));
    }
    let base = r.range.map(|(from, _)| from).unwrap_or(Micros::ZERO);
    let rate = u64::from(SAMPLE_RATE);
    let samples_of = |t: Micros| t.0 as u64 * rate / 1_000_000;
    let total = (std::fs::metadata(&audio).map_err(io_err)?.len() / 4) as usize;
    let (piece, margin) = (samples_of(CHUNK) as usize, samples_of(OVERLAP) as usize);
    let chunks = total.div_ceil(piece).max(1);
    let mut f = std::fs::File::open(&audio).map_err(io_err)?;
    let mut words = Vec::new();
    let mut db: Vec<f32> = Vec::new();
    for c in 0..chunks {
        if cancel.load(Ordering::SeqCst) {
            return Err(SttError::Cancelled);
        }
        // the piece owns [c * CHUNK, (c + 1) * CHUNK); it hears a little more on each side
        let (from, to) = (
            (c * piece).saturating_sub(margin),
            ((c + 1) * piece + margin).min(total),
        );
        f.seek(SeekFrom::Start(from as u64 * 4)).map_err(io_err)?;
        let mut buf = vec![0u8; to.saturating_sub(from) * 4];
        let mut got = 0;
        while got < buf.len() {
            let k = f.read(&mut buf[got..]).map_err(io_err)?;
            if k == 0 {
                break;
            }
            got += k;
        }
        let (samples, _) = buf[..got - got % 4].as_chunks::<4>();
        let pcm: Vec<f32> = samples.iter().map(|b| f32::from_le_bytes(*b)).collect();
        if level {
            // the piece owns [c * piece, (c + 1) * piece), counted from the start of `pcm`
            let own_from = (c * piece).saturating_sub(from).min(pcm.len());
            let own_to = (((c + 1) * piece).min(total))
                .saturating_sub(from)
                .min(pcm.len());
            db.extend(crate::speech_regions::envelope_db(
                &pcm[own_from..own_to.max(own_from)],
                SAMPLE_RATE,
            ));
        }
        let offset = base + Micros((from as u64 * 1_000_000 / rate) as i64);
        let t = transcriber.transcribe(&pcm, offset, language.as_deref(), cancel)?;
        if language.is_none() {
            *language = t.language;
        }
        // a word belongs to the piece it starts in: kept once, never cut (REQ-178)
        let (own_from, own_to) = (
            base + Micros(CHUNK.0 * c as i64),
            base + Micros(CHUNK.0 * (c as i64 + 1)),
        );
        words.extend(
            t.words
                .into_iter()
                .filter(|w| w.start >= own_from && (w.start < own_to || c + 1 == chunks)),
        );
        progress((c + 1) as f32 / chunks as f32);
    }
    let _ = std::fs::remove_file(&audio);
    Ok((words, db))
}

/// The speech regions of a recognised range, with the setting the program uses
/// ([`crate::speech_regions::FROZEN`]); `None` when there is no such setting (the recognised
/// times are used) or no level.
fn speech_of(db: &[f32], start: Micros) -> Option<crate::align::SpeechRegions> {
    let params = crate::speech_regions::FROZEN?;
    (!db.is_empty()).then(|| crate::align::SpeechRegions::new(db, start, params))
}

/// Runs a creation (synchronous, testable). `transcriber` is `None` when the speech
/// engine could not be loaded (`why`): parts matching a subtitle track then keep its text
/// with words spread evenly; parts that need recognition fail.
pub fn run(
    job: &SttJob,
    runner: &dyn Runner,
    mut transcriber: Option<&mut dyn Transcriber>,
    why: Option<&SttError>,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<SttEvent>,
) -> Result<SttResult, SttError> {
    let work = crate::base::private::Work::new(&job.work_root).map_err(io_err)?;
    let n = job.ranges.len().max(1) as f32;
    let mut result = SttResult::default();
    // the language chosen by the user, else the one of the first subtitle track used,
    // else the one detected in the speech
    let track_language = job
        .ranges
        .iter()
        .filter(|r| !matches!(r.mode, Mode::Recognise))
        .find_map(|r| r.track_language.clone())
        .filter(|l| crate::media::valid_language(l))
        .map(|l| iso639_2_to_1(&l).map(str::to_string).unwrap_or(l));
    let mut detected = job.language.clone();
    for (i, r) in job.ranges.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err(SttError::Cancelled);
        }
        let mut progress = |p: f32| {
            let _ = tx.send(SttEvent::Progress((i as f32 + p) / n));
        };
        let lines = match &r.mode {
            Mode::Recognise => {
                let t = transcriber
                    .as_deref_mut()
                    .ok_or_else(|| why.cloned().unwrap_or(SttError::NotAvailable))?;
                let words = recognise(
                    job,
                    runner,
                    t,
                    work.path(),
                    r,
                    &mut detected,
                    cancel,
                    &mut progress,
                )?;
                words_to_lines(r.media, &words)
            }
            Mode::Spread { track } => {
                let cues = read_track(&job.ffmpeg, runner, work.path(), &r.path, *track, r.range)?;
                progress(1.0);
                crate::align::spread(r.media, &cues)
            }
            Mode::Retime { cues } => {
                let cues = cues_in(cues, r.range);
                result.unmatched.1 += cues.len();
                let mut language = job.language.clone();
                let t = transcriber
                    .as_deref_mut()
                    .ok_or_else(|| why.cloned().unwrap_or(SttError::NotAvailable))?;
                let (words, db) = recognise_with_level(
                    job,
                    runner,
                    t,
                    work.path(),
                    r,
                    &mut language,
                    cancel,
                    &mut progress,
                    crate::speech_regions::FROZEN.is_some(),
                )?;
                if detected.is_none() {
                    detected = language;
                }
                let start = r.range.map_or(Micros::ZERO, |(from, _)| from);
                let speech = speech_of(&db, start);
                let a = crate::align::retime_with(r.media, &cues, &words, speech.as_ref());
                result.unmatched.0 += a.unmatched;
                a.lines
            }
            Mode::Align { track } => {
                let cues = read_track(&job.ffmpeg, runner, work.path(), &r.path, *track, r.range)?;
                result.unmatched.1 += cues.len();
                let mut language = job.language.clone().or_else(|| {
                    r.track_language
                        .as_deref()
                        .and_then(iso639_2_to_1)
                        .map(str::to_string)
                });
                let words = match transcriber.as_deref_mut() {
                    None => Err(why.cloned().unwrap_or(SttError::NotAvailable)),
                    Some(t) => recognise_with_level(
                        job,
                        runner,
                        t,
                        work.path(),
                        r,
                        &mut language,
                        cancel,
                        &mut progress,
                        crate::speech_regions::FROZEN.is_some(),
                    ),
                };
                match words {
                    Ok((words, db)) => {
                        let start = r.range.map_or(Micros::ZERO, |(from, _)| from);
                        let speech = speech_of(&db, start);
                        let a = crate::align::align_with(r.media, &cues, &words, speech.as_ref());
                        result.unmatched.0 += a.unmatched;
                        a.lines
                    }
                    Err(SttError::Cancelled) => return Err(SttError::Cancelled),
                    Err(e) => {
                        // the track's text is never lost: its words are spread evenly
                        result.unmatched.0 += cues.len();
                        result.fallback = Some(format!(
                            "The words of the video's subtitles could not be matched to the \
                             speech ({e}); they are spread evenly over each line."
                        ));
                        progress(1.0);
                        crate::align::spread(r.media, &cues)
                    }
                }
            }
        };
        // all or nothing: a cancel during the last step still gives nothing
        if cancel.load(Ordering::SeqCst) {
            return Err(SttError::Cancelled);
        }
        result.ranges.push(RangeResult {
            media: r.media,
            range: r.range,
            lines,
        });
    }
    result.language = job.language.clone().or(track_language).or(detected);
    Ok(result)
}

/// A running creation.
pub struct SttHandle {
    pub rx: Receiver<SttEvent>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SttHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Waits for the end (tests).
    pub fn join(mut self) -> Vec<SttEvent> {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.rx.try_iter().collect()
    }
}

impl Drop for SttHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Starts a creation in a thread. Only one runs at a time (the caller enforces it). The
/// model is checked and loaded only when some part needs speech recognition.
pub fn start(job: SttJob, runner: crate::jobs::Limited, factory: TranscriberFactory) -> SttHandle {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let thread = std::thread::spawn(move || {
        let runner = runner.cancellable(Arc::clone(&flag));
        let loaded = if job.needs_model() {
            let checked = match &job.model_check {
                Some(spec) => verify_cached(spec, &job.model),
                None => Ok(()),
            };
            Some(checked.and_then(|()| factory(&job.model, job.threads)))
        } else {
            None
        };
        let result = match loaded {
            None => run(&job, &runner, None, None, &flag, &tx),
            Some(Ok(mut t)) => run(&job, &runner, Some(t.as_mut()), None, &flag, &tx),
            Some(Err(e)) => run(&job, &runner, None, Some(&e), &flag, &tx),
        };
        let ev = match result {
            Ok(r) => SttEvent::Done(r),
            Err(SttError::Cancelled) => SttEvent::Cancelled,
            Err(e) => SttEvent::Failed(e.to_string()),
        };
        let _ = tx.send(ev);
    });
    SttHandle {
        rx,
        cancel,
        thread: Some(thread),
    }
}

/// Model installation running in a thread.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelEvent {
    Progress(f32),
    Installed(SubtitleQuality, PathBuf),
    Failed(String),
}

/// How the model is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSource {
    Download,
    LocalFile(PathBuf),
}

/// Installs the file of `level` in a thread; events arrive on the returned channel.
pub fn install_model(
    store: ModelStore,
    level: SubtitleQuality,
    source: ModelSource,
    fetcher: Option<Arc<dyn ModelFetcher>>,
    cancel: Arc<AtomicBool>,
) -> Receiver<ModelEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = match source {
            ModelSource::Download => match fetcher {
                Some(f) => {
                    let ptx = tx.clone();
                    store.install_download(level, f.as_ref(), &cancel, &mut |p| {
                        let _ = ptx.send(ModelEvent::Progress(p));
                    })
                }
                None => Err(SttError::NotAvailable),
            },
            ModelSource::LocalFile(p) => store.install_local(level, &p),
        };
        let _ = tx.send(match r {
            Ok(p) => ModelEvent::Installed(level, p),
            Err(e) => ModelEvent::Failed(e.to_string()),
        });
    });
    rx
}

#[cfg(feature = "stt")]
// The whisper.cpp abort callback is a C function pointer: see the SAFETY comments.
#[allow(unsafe_code)]
pub mod whisper {
    //! whisper.cpp through whisper-rs (CPU only). Covered by the gated integration test
    //! `real_speech_is_transcribed` (needs `VIDEOLORE_STT_MODEL`).
    use super::*;
    use std::ffi::c_void;
    use whisper_rs::{
        FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperError,
        WhisperState,
    };

    /// Flash attention in the CPU encoder/decoder. Measured in 0.3.0 on an 8-thread AVX2
    /// machine: about 40% slower for the Fast file and slower for Balanced too, so it stays
    /// off (whisper.cpp's CPU path does not benefit from it).
    pub const FLASH_ATTENTION: bool = false;

    /// A loaded model plus one decoding state reused for every chunk of a job.
    pub struct WhisperTranscriber {
        state: WhisperState,
        threads: usize,
    }

    impl WhisperTranscriber {
        pub fn load(model: &Path, threads: usize) -> Result<WhisperTranscriber, SttError> {
            whisper_rs::install_logging_hooks();
            let mut params = WhisperContextParameters::default();
            params.flash_attn(FLASH_ATTENTION);
            let ctx = WhisperContext::new_with_params(model, params)
                .map_err(|e| SttError::Model(describe(&e)))?;
            let state = ctx
                .create_state()
                .map_err(|e| SttError::Model(describe(&e)))?;
            Ok(WhisperTranscriber {
                state,
                threads: threads.max(1),
            })
        }
    }

    /// Readable text for a whisper-rs error.
    pub fn describe(e: &WhisperError) -> String {
        match e {
            WhisperError::GenericError(code) => whisper_full_error(*code),
            other => other.to_string(),
        }
    }

    /// Abort callback given to whisper.cpp: `data` points to the cancel flag.
    ///
    /// whisper-rs' own `set_abort_callback_safe` (0.16.0) is not used: it hands whisper.cpp a
    /// pointer to a `Box<dyn FnMut>` but its trampoline reads it as the closure itself, so the
    /// "cancel flag" it loads is whatever happens to be on the heap next to the box. With
    /// leftover bytes there, every encode is reported as aborted (code -6).
    ///
    /// # Safety
    /// `data` must be null or point to an `AtomicBool` that stays alive for the call.
    pub unsafe extern "C" fn abort_requested(data: *mut c_void) -> bool {
        // SAFETY: guaranteed by the caller (see `set_cancel_flag`): null or a live AtomicBool.
        unsafe { data.cast::<AtomicBool>().as_ref() }.is_some_and(|f| f.load(Ordering::SeqCst))
    }

    /// Makes whisper.cpp stop as soon as `flag` is set.
    ///
    /// The params only hold a raw pointer to `flag`: the `'f` bound ties them to it, so the
    /// flag outlives every use of the params (they are consumed by `WhisperState::full`).
    pub fn set_cancel_flag<'f>(params: &mut FullParams<'f, 'f>, flag: &'f AtomicBool) {
        // SAFETY: `abort_requested` only reads the AtomicBool behind the pointer, which lives
        // at least as long as `params` (lifetime 'f above); AtomicBool is safe to read from
        // the whisper.cpp worker threads.
        unsafe {
            params.set_abort_callback(Some(abort_requested));
            params.set_abort_callback_user_data(std::ptr::from_ref(flag).cast_mut().cast());
        }
    }

    impl Transcriber for WhisperTranscriber {
        fn transcribe(
            &mut self,
            pcm: &[f32],
            offset: Micros,
            language: Option<&str>,
            cancel: &Arc<AtomicBool>,
        ) -> Result<Transcript, SttError> {
            let err = |e: WhisperError| SttError::Transcription(describe(&e));
            let state = &mut self.state;
            let lang = language.unwrap_or("auto").to_string();
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_n_threads(self.threads as i32);
            params.set_language(Some(&lang));
            params.set_token_timestamps(true);
            params.set_split_on_word(true);
            params.set_max_len(1);
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            set_cancel_flag(&mut params, cancel);
            let r = state.full(params, pcm);
            if cancel.load(Ordering::SeqCst) {
                return Err(SttError::Cancelled);
            }
            r.map_err(err)?;
            let language =
                whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(str::to_string);
            let mut words = Vec::new();
            for seg in state.as_iter() {
                let text = seg.to_str_lossy().map_err(err)?.trim().to_string();
                if text.is_empty() || text.starts_with('[') || text.starts_with('(') {
                    continue;
                }
                // timestamps are in centiseconds; the alignment of the first token with the
                // audio (DTW) is the start of the word when the model has it
                // timestamps are in centiseconds
                words.push(Word {
                    start: offset + Micros(seg.start_timestamp() * 10_000),
                    end: offset + Micros(seg.end_timestamp() * 10_000),
                    text,
                });
            }
            Ok(Transcript { language, words })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn abort_callback_reads_exactly_the_cancel_flag() {
            let flag = AtomicBool::new(false);
            let data = std::ptr::from_ref(&flag).cast_mut().cast();
            // SAFETY: `flag` is alive for both calls.
            assert!(!unsafe { abort_requested(data) });
            flag.store(true, Ordering::SeqCst);
            assert!(unsafe { abort_requested(data) });
            // SAFETY: null is allowed.
            assert!(!unsafe { abort_requested(std::ptr::null_mut()) });
        }

        #[test]
        fn cancel_flag_is_wired_into_the_params() {
            let flag = AtomicBool::new(false);
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            set_cancel_flag(&mut params, &flag);
            drop(params);
            assert!(!flag.load(Ordering::SeqCst));
        }

        #[test]
        fn errors_are_described() {
            assert!(describe(&WhisperError::GenericError(-6)).contains("encoder"));
            assert_eq!(
                describe(&WhisperError::NoSamples),
                WhisperError::NoSamples.to_string()
            );
        }
    }
}

#[cfg(feature = "stt")]
pub mod download {
    //! HTTPS download of the speech model with ureq (rustls). The only network code.
    use super::*;
    use std::time::Duration;

    pub struct UreqFetcher;

    impl ModelFetcher for UreqFetcher {
        fn fetch(
            &self,
            url: &str,
            max_bytes: u64,
            out: &mut dyn Write,
            progress: &mut dyn FnMut(u64),
            cancel: &AtomicBool,
        ) -> Result<(), SttError> {
            let fail = |e: String| SttError::Download(e);
            if !url.starts_with("https://") {
                return Err(fail("only HTTPS downloads are allowed".into()));
            }
            // ring stays the crypto provider: ureq 3.6 would otherwise build aws-lc-rs, a
            // second C library. rustls marks ring's provider as lacking post-quantum key
            // exchange; the model is a public file checked by its SHA-256.
            #[allow(deprecated)]
            let provider = rustls::crypto::ring::default_provider();
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(5)
                .timeout_connect(Some(Duration::from_secs(30)))
                .timeout_per_read(Some(Duration::from_secs(60)))
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .unversioned_rustls_crypto_provider(std::sync::Arc::new(provider))
                        .build(),
                )
                .build()
                .into();
            let resp = agent.get(url).call().map_err(|e| fail(e.to_string()))?;
            let mut body = resp
                .into_body()
                .into_with_config()
                .limit(max_bytes)
                .reader();
            let mut buf = vec![0u8; 1 << 16];
            let mut total = 0u64;
            loop {
                if cancel.load(Ordering::SeqCst) {
                    return Err(SttError::Cancelled);
                }
                let n = body.read(&mut buf).map_err(|e| fail(e.to_string()))?;
                if n == 0 {
                    return Ok(());
                }
                out.write_all(&buf[..n]).map_err(download_io)?;
                total += n as u64;
                progress(total);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn refuses_plain_http_without_network() {
            let mut sink = Vec::new();
            let e = UreqFetcher
                .fetch(
                    "http://example.invalid/model.bin",
                    100,
                    &mut sink,
                    &mut |_| {},
                    &AtomicBool::new(false),
                )
                .unwrap_err();
            assert!(matches!(e, SttError::Download(m) if m.contains("HTTPS")));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
