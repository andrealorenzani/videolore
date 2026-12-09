// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Text items (REQ-108 to REQ-111): a text shown for a while at a place of the picture,
//! with fade in, fade out, blink and slide effects, a colour and a font. Items live on
//! the **timeline** (they do not move when the video is edited, like music). Everything
//! here is pure: the model, its validation (projects are untrusted input) and the ASS
//! events that burn the text in, used by the preview and the export alike.

use crate::ass::{self, AssEvent, font_px};
pub use crate::base::font::{DEFAULT_FONT, MAX_FONT, valid_font};
use crate::base::pos::{Anchor360, POS_MAX, Pos};
use crate::fonts;
use crate::measure::{self, Shaped};
use crate::subtitles::{MAX_TEXT, SIZE_NORMAL};
use crate::time::Micros;
use serde::{Deserialize, Serialize};

/// Shortest time to live.
pub const MIN_TTL: Micros = Micros(100_000);
/// Time to live of a new text.
pub const DEFAULT_TTL: Micros = Micros(3_000_000);
/// Time to live and box of a new timer (4.1.0, REQ-406): the box is in thousandths.
pub const DEFAULT_TIMER_TTL: Micros = Micros(12_000_000);
pub const DEFAULT_TIMER_WIDTH: u16 = 400;
pub const DEFAULT_TIMER_HEIGHT: u16 = 200;
/// Shortest and longest setting of an effect.
pub const EFFECT_MIN: Micros = Micros(100_000);
pub const EFFECT_MAX: Micros = Micros(5_000_000);
/// Setting of an effect when it is switched on.
pub const EFFECT_DEFAULT: Micros = Micros(500_000);
/// Longest time to live a file may claim (a day): the video length is only a limit when
/// editing, because a video may be cut shorter after the text was placed.
pub const MAX_TTL: Micros = Micros(86_400_000_000);
/// Narrowest and widest box of a text, in thousandths of the picture width (REQ-116).
pub const WIDTH_MIN: u16 = 100;
pub const WIDTH_MAX: u16 = 1000;
/// Width of a new text (80% of the picture width).
pub const DEFAULT_WIDTH: u16 = 800;
/// Lowest, highest and default height of a text box, in thousandths of the picture height
/// (REQ-159: 5% to 100%; a new box is 20% high).
pub const HEIGHT_MIN: u16 = 50;
pub const HEIGHT_MAX: u16 = 1000;
pub const DEFAULT_HEIGHT: u16 = 200;
/// Smallest best-fit text height, in thousandths of the picture height (2%).
pub const MIN_FIT: u32 = measure::MIN_SIZE;
/// Largest text height, in thousandths of the picture height (REQ-157: 10%).
pub const MAX_FIT: u32 = measure::MAX_SIZE;
/// Range of a text's own maximum size, in thousandths of the picture height: 2% to 50%
/// (REQ-323; 2% is the smallest size of the fit).
pub const MAX_SIZE_MIN: u16 = 20;
pub const MAX_SIZE_MAX: u16 = 500;
/// What the Maximum size field says when its value is refused (REQ-323).
pub const MAX_SIZE_REFUSED: &str = "Enter a size from 2 to 50, or leave it empty";

/// A text's maximum size as typed in its field, in percent of the picture height: empty is
/// no maximum (`None`, the default cap); else a number from 2 to 50 with at most one decimal.
/// The value is returned in thousandths of the picture height.
pub fn parse_max_size(typed: &str) -> Result<Option<u16>, &'static str> {
    let t = typed.trim().trim_end_matches('%').trim();
    if t.is_empty() {
        return Ok(None);
    }
    let v: f64 = t.replace(',', ".").parse().map_err(|_| MAX_SIZE_REFUSED)?;
    let tenths = (v * 10.0).round();
    if !v.is_finite() || (v * 10.0 - tenths).abs() > 1e-6 {
        return Err(MAX_SIZE_REFUSED);
    }
    let p = tenths as i64;
    if (i64::from(MAX_SIZE_MIN)..=i64::from(MAX_SIZE_MAX)).contains(&p) {
        Ok(Some(p as u16))
    } else {
        Err(MAX_SIZE_REFUSED)
    }
}

/// A maximum size as shown in its field: percent with at most one decimal, empty for none.
pub fn show_max_size(m: Option<u16>) -> String {
    match m {
        None => String::new(),
        Some(p) if p % 10 == 0 => format!("{}", p / 10),
        Some(p) => format!("{}.{}", p / 10, p % 10),
    }
}
/// Limits of the ASS events of one item and of a project.
pub const MAX_EVENTS_ITEM: usize = 2000;
pub const MAX_EVENTS_TOTAL: usize = 20_000;
/// Most lines of a text and longest family name.
pub const MAX_LINES: usize = 200;
/// Text items of a project.
pub const MAX_ITEMS: usize = 5000;
/// Where a new text starts: centred, in the lower third.
pub const DEFAULT_PLACE: Pos = Pos { x: 5000, y: 8300 };

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct TextId(pub u64);

/// Where a sliding text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideDir {
    Left,
    Right,
    Top,
    Bottom,
}

impl SlideDir {
    pub const ALL: [SlideDir; 4] = [
        SlideDir::Left,
        SlideDir::Right,
        SlideDir::Top,
        SlideDir::Bottom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SlideDir::Left => "from left",
            SlideDir::Right => "from right",
            SlideDir::Top => "from top",
            SlideDir::Bottom => "from bottom",
        }
    }
}

/// The four effects of a text; each has its own time when on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct TextEffects {
    #[serde(default)]
    pub fade_in: Option<Micros>,
    #[serde(default)]
    pub fade_out: Option<Micros>,
    #[serde(default)]
    pub blink: Option<Micros>,
    #[serde(default)]
    pub slide: Option<(SlideDir, Micros)>,
}

impl TextEffects {
    pub fn any(&self) -> bool {
        self.fade_in.is_some()
            || self.fade_out.is_some()
            || self.blink.is_some()
            || self.slide.is_some()
    }
}

/// What keeps a text readable on a busy picture (REQ-158).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Readability {
    /// Nothing around the letters (what a text of a project saved before 2.0.3 opens as).
    #[default]
    None,
    /// A black outline, 6% of the text size wide.
    Outline,
    /// A black box behind the lines, 60% opaque, padded by 10% of the text size.
    Box,
}

impl Readability {
    pub const ALL: [Readability; 3] = [Readability::None, Readability::Outline, Readability::Box];

    pub fn name(self) -> &'static str {
        match self {
            Readability::None => "None",
            Readability::Outline => "Outline",
            Readability::Box => "Background box",
        }
    }

    /// Width in pixels of the outline, or the padding of the box, at text size `px`.
    pub fn border(self, px: f64) -> f64 {
        match self {
            Readability::None => 0.0,
            Readability::Outline => (px * 0.06).round().max(1.0),
            Readability::Box => (px * 0.10).round().max(1.0),
        }
    }
}

fn default_height() -> u16 {
    DEFAULT_HEIGHT
}

/// One text on the timeline.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextItem {
    pub id: TextId,
    /// Lines separated by `\n`.
    pub text: String,
    /// Timeline time of the first picture.
    pub start: Micros,
    /// Time to live.
    pub ttl: Micros,
    #[serde(default)]
    pub effects: TextEffects,
    pub colour: [u8; 3],
    /// Family name; empty = the bundled font.
    #[serde(default)]
    pub font: String,
    /// Centre of the text box (flat picture).
    pub place: Pos,
    /// Width of the box in thousandths of the picture width, `WIDTH_MIN..=WIDTH_MAX`
    /// (1.4.0). The text size is the best fit of that box ([`layout`]).
    pub width: u16,
    /// Height of the box in thousandths of the picture height, `HEIGHT_MIN..=HEIGHT_MAX`
    /// (2.0.3, REQ-159); a project saved before has 20%.
    #[serde(default = "default_height")]
    pub height: u16,
    /// Outline or background box (2.0.3, REQ-158); a project saved before has none.
    #[serde(default)]
    pub readability: Readability,
    /// The shadow of the letters or of the box (2.1.0, REQ-306); a project saved before has none.
    #[serde(default, skip_serializing_if = "crate::base::shadow::Shadow::is_none")]
    pub shadow: crate::base::shadow::Shadow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor360>,
    /// The text's own maximum size, thousandths of the picture height in
    /// `MAX_SIZE_MIN..=MAX_SIZE_MAX` (2.2.0, REQ-323); `None`: the default cap
    /// ([`MAX_FIT`]). Project format 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u16>,
    /// A picture item (2.0.4, REQ-287): the image is drawn in the box instead of text; the
    /// text is its file name, shown on the timeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Box<crate::picture::Picture>>,
    /// A timer (4.1.0, REQ-406): the box shows a countdown or a growing time instead of the
    /// text, which is the longest time it shows (the box is fitted to it). Format 18.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<crate::timer::TimerSpec>,
    /// The duration of each word in hundredths of a second, for the word highlight of a
    /// subtitle line fixed to the sphere (REQ-257); never saved, empty for a text item.
    #[serde(skip)]
    pub karaoke: Vec<u32>,
}

/// The text with line breaks normalised and control characters removed; `None` when
/// nothing is left or it is too long.
pub fn clean_text(text: &str) -> Option<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let t: String = t
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    let t = t.trim_matches('\n').to_string();
    let lines = t.split('\n');
    if t.trim().is_empty()
        || lines.clone().count() > MAX_LINES
        || lines.into_iter().any(|l| l.chars().count() > MAX_TEXT)
    {
        return None;
    }
    Some(t)
}

impl TextItem {
    /// A new item at `start` with the defaults of REQ-108 (white, 3 s, lower third).
    pub fn new(id: TextId, text: String, start: Micros) -> TextItem {
        TextItem {
            id,
            text,
            start,
            ttl: DEFAULT_TTL,
            effects: TextEffects::default(),
            colour: [255, 255, 255],
            font: String::new(),
            place: DEFAULT_PLACE,
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            readability: Readability::Outline,
            shadow: crate::base::shadow::Shadow::default(),
            anchor: None,
            max_size: None,
            picture: None,
            timer: None,
            karaoke: Vec::new(),
        }
    }

    /// A new timer item at `start` (REQ-406): 10 s, centred on the picture, with a box that
    /// alone decides the size.
    pub fn new_timer(id: TextId, spec: crate::timer::TimerSpec, start: Micros) -> TextItem {
        let mut t = TextItem::new(id, String::new(), start);
        t.timer = Some(spec);
        t.ttl = DEFAULT_TIMER_TTL;
        t.place = Pos { x: 5000, y: 5000 };
        t.width = DEFAULT_TIMER_WIDTH;
        t.height = DEFAULT_TIMER_HEIGHT;
        t.max_size = Some(MAX_SIZE_MAX);
        t.sync_timer_text();
        t
    }

    /// Writes the longest time of a timer as its text, after its settings or its length
    /// changed (nothing for another item).
    pub fn sync_timer_text(&mut self) {
        if let Some(spec) = self.timer {
            self.text = spec.widest(self.ttl);
        }
    }

    /// The largest size the text may have, thousandths of the picture height: its own
    /// maximum, or the default cap (REQ-157, REQ-323).
    pub fn cap(&self) -> u32 {
        self.max_size.map_or(MAX_FIT, u32::from)
    }

    /// A new picture item at `start`: 3 s, a box with the picture's proportions in the
    /// middle of a `frame`-sized picture (REQ-287).
    pub fn new_picture(
        id: TextId,
        picture: crate::picture::Picture,
        start: Micros,
        frame: (u32, u32),
    ) -> TextItem {
        let (w, h) = picture.default_box(frame);
        let mut t = TextItem::new(id, picture.name(), start);
        t.text = clean_text(&t.text).unwrap_or_else(|| "picture".into());
        t.place = Pos { x: 5000, y: 5000 };
        t.width = w.clamp(WIDTH_MIN, WIDTH_MAX);
        t.height = h.clamp(HEIGHT_MIN, HEIGHT_MAX);
        t.picture = Some(Box::new(picture));
        t
    }

    pub fn end(&self) -> Micros {
        self.start + self.ttl
    }

    /// Checks every value of an item (a project file is untrusted input).
    pub fn validate(&self) -> Result<(), String> {
        if let Some(t) = self.timer {
            if self.ttl > crate::timer::MAX_LEN {
                return Err(crate::timer::TOO_LONG.into());
            }
            if t.set_secs > crate::timer::MAX_SET || self.picture.is_some() {
                return Err("text item with an invalid timer".into());
            }
        }
        if clean_text(&self.text).as_deref() != Some(self.text.as_str()) {
            return Err("text item with an invalid text".into());
        }
        if self.start < Micros::ZERO || self.start > MAX_TTL {
            return Err("text item starting outside the timeline".into());
        }
        if self.ttl < MIN_TTL || self.ttl > MAX_TTL {
            return Err("text item with an invalid time to live".into());
        }
        let ok = |t: Micros| (EFFECT_MIN..=EFFECT_MAX).contains(&t);
        let e = &self.effects;
        if [e.fade_in, e.fade_out, e.blink, e.slide.map(|s| s.1)]
            .into_iter()
            .flatten()
            .any(|t| !ok(t))
        {
            return Err("text effect time outside 0.1 to 5 s".into());
        }
        if !valid_font(&self.font) {
            return Err("text item with an invalid font name".into());
        }
        if self
            .max_size
            .is_some_and(|m| !(MAX_SIZE_MIN..=MAX_SIZE_MAX).contains(&m))
        {
            return Err("text item with a maximum size outside 2 to 50".into());
        }
        if !self.place.is_valid()
            || !(WIDTH_MIN..=WIDTH_MAX).contains(&self.width)
            || !(HEIGHT_MIN..=HEIGHT_MAX).contains(&self.height)
        {
            return Err("text item with an invalid place or box".into());
        }
        if self.anchor.is_some_and(|a| !a.is_valid()) {
            return Err("text item with an invalid 360 anchor".into());
        }
        if self.picture.as_ref().is_some_and(|p| !p.is_valid()) {
            return Err("text item with an invalid picture".into());
        }
        if event_count(self) > MAX_EVENTS_ITEM {
            return Err("text item with too many blinks".into());
        }
        Ok(())
    }
}

/// The text items of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Texts {
    pub items: Vec<TextItem>,
    pub next_id: u64,
}

/// Why an edit of the text items was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    #[error("no such text")]
    Unknown,
    #[error("{0}")]
    Invalid(String),
}

impl Texts {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: TextId) -> Option<&TextItem> {
        self.items.iter().find(|t| t.id == id)
    }

    /// Reserves a new id.
    pub fn new_id(&mut self) -> TextId {
        self.next_id += 1;
        TextId(self.next_id)
    }

    /// Adds an item; refused when it, or the project, would carry too many events.
    pub fn add(&mut self, mut item: TextItem) -> Result<TextId, TextError> {
        item.sync_timer_text();
        item.validate().map_err(TextError::Invalid)?;
        if self.items.len() >= MAX_ITEMS
            || self.total_events() + event_count(&item) > MAX_EVENTS_TOTAL
        {
            return Err(TextError::Invalid(
                "too many text effects in this project".into(),
            ));
        }
        let id = item.id;
        self.next_id = self.next_id.max(id.0);
        self.items.push(item);
        Ok(id)
    }

    /// Replaces the item with the same id.
    pub fn replace(&mut self, mut item: TextItem) -> Result<(), TextError> {
        item.sync_timer_text();
        item.validate().map_err(TextError::Invalid)?;
        let i = self
            .items
            .iter()
            .position(|t| t.id == item.id)
            .ok_or(TextError::Unknown)?;
        let others: usize = self
            .items
            .iter()
            .filter(|t| t.id != item.id)
            .map(event_count)
            .sum();
        if others + event_count(&item) > MAX_EVENTS_TOTAL {
            return Err(TextError::Invalid(
                "too many text effects in this project".into(),
            ));
        }
        self.items[i] = item;
        Ok(())
    }

    pub fn remove(&mut self, id: TextId) -> Result<(), TextError> {
        let i = self
            .items
            .iter()
            .position(|t| t.id == id)
            .ok_or(TextError::Unknown)?;
        self.items.remove(i);
        Ok(())
    }

    pub fn total_events(&self) -> usize {
        self.items.iter().map(event_count).sum()
    }

    /// The items shown at timeline time `t`.
    pub fn shown_at(&self, t: Micros) -> Vec<&TextItem> {
        self.items
            .iter()
            .filter(|i| t >= i.start && t < i.end())
            .collect()
    }

    /// Checks a whole list read from a file.
    pub fn validate(&self) -> Result<(), String> {
        if self.items.len() > MAX_ITEMS {
            return Err("too many text items".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for i in &self.items {
            if !seen.insert(i.id) {
                return Err("duplicate text id".into());
            }
            i.validate()?;
        }
        if self.total_events() > MAX_EVENTS_TOTAL {
            return Err("too many text effects in the project".into());
        }
        Ok(())
    }
}

mod events;
mod layout;
mod timing;

pub use events::*;
pub use layout::*;
pub use timing::*;

#[cfg(test)]
mod size_tests;
#[cfg(test)]
mod tests;
