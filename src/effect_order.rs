// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The order of the movable effects of a clip (REQ-304, REQ-311): which row is drawn over which.
//! Pure: rows are named by their kind and a number, the lists are top first (the top row is
//! drawn last, on top of the others). Nothing here knows the project; it only orders.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One movable row of the Applied effects list of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Row {
    /// Apply LUT.
    Lut,
    /// A flat text item (its id).
    Text(u64),
    /// A picture item (its id).
    Picture(u64),
    /// The subtitle lines of the clip, as one row.
    Subtitles,
    /// The clip's Volume: a row of the sound group (2.2.0, REQ-320), see [`crate::order_chain`].
    Volume,
    /// The clip's Clean audio: a row of the sound group (2.2.0).
    Clean,
    /// The Crop of format 13 (removed in 2.3.0, REQ-283): never made, read only so that the
    /// loader can drop it without calling it damaged (REQ-332).
    Crop,
    /// An overlap of the clip (2.3.0, REQ-331): a row of the picture group, drawn over the
    /// picture items (its id).
    Overlap(u64),
    /// Change aspect (the clip's frame: the fit and the background), a row of the picture group.
    Frame,
    /// The clip's Scale, a row of the picture group.
    Scale,
    /// The clip's Move, a row of the picture group.
    Move,
    /// The clip's Fade IN/OUT (every fade the clip has), a row of the picture group.
    Fade,
    /// The clip's Vignette (4.1.0, REQ-409), a row of the picture group.
    Vignette,
    /// A row read from a damaged file: never made by the program, removed when a project is
    /// opened (with a note).
    Unknown,
}

/// The names of the rows without an id, as written in the project file: the single list
/// read by [`Row::name`] and [`Row::parse`] (a new kind of row is one entry here).
const NAMED: [(Row, &str); 11] = [
    (Row::Lut, "lut"),
    (Row::Subtitles, "subtitles"),
    (Row::Volume, "volume"),
    (Row::Clean, "clean"),
    (Row::Crop, "crop"),
    (Row::Frame, "frame"),
    (Row::Scale, "scale"),
    (Row::Move, "move"),
    (Row::Fade, "fade"),
    (Row::Vignette, "vignette"),
    (Row::Unknown, "unknown"),
];

/// The prefixes of the rows with an id (`text:<id>`…), and how each row is made from its id.
type MakeRow = fn(u64) -> Row;
const WITH_ID: [(&str, MakeRow); 3] = [
    ("text:", Row::Text),
    ("picture:", Row::Picture),
    ("overlap:", Row::Overlap),
];

impl Row {
    /// The name written in the project file: `lut`, `subtitles`, `text:<id>`, `picture:<id>`.
    pub fn name(self) -> String {
        let (prefix, id) = match self {
            Row::Text(i) => ("text:", i),
            Row::Picture(i) => ("picture:", i),
            Row::Overlap(i) => ("overlap:", i),
            _ => {
                let named = NAMED.iter().find(|(r, _)| *r == self);
                return named.map_or("unknown", |(_, n)| n).into();
            }
        };
        format!("{prefix}{id}")
    }

    /// The row of a name written by [`Row::name`]; anything else is [`Row::Unknown`].
    pub fn parse(s: &str) -> Row {
        if let Some((r, _)) = NAMED.iter().find(|(_, n)| *n == s) {
            return *r;
        }
        WITH_ID
            .iter()
            .find_map(|(prefix, make)| {
                let id = s.strip_prefix(prefix)?.parse::<u64>().ok()?;
                Some(make(id))
            })
            .unwrap_or(Row::Unknown)
    }
}

impl Serialize for Row {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.name())
    }
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Row, D::Error> {
        // a value that is not a text is a damaged row, not an error that refuses the file
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Other(serde::de::IgnoredAny),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Name(s) => Row::parse(&s),
            Raw::Other(_) => Row::Unknown,
        })
    }
}

/// The movable rows a clip has now, each kind in the order of the project's items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Present {
    pub lut: bool,
    /// Flat text items, in item order.
    pub texts: Vec<u64>,
    /// Picture items, in item order.
    pub pictures: Vec<u64>,
    /// The overlaps of the clip (2.3.0), in the order they were added.
    pub overlaps: Vec<u64>,
    pub subtitles: bool,
    /// The clip has a Change aspect, its own or the project's.
    pub frame: bool,
    pub scale: bool,
    pub moved: bool,
    /// The clip has a fade (at the start, at the end or with a neighbour).
    pub fade: bool,
    pub vignette: bool,
}

impl Present {
    /// Whether the clip has no movable row of the 2.1.0 kind (Apply LUT, texts, pictures, lines).
    pub fn is_empty(&self) -> bool {
        !self.lut
            && !self.subtitles
            && self.texts.is_empty()
            && self.pictures.is_empty()
            && self.overlaps.is_empty()
    }

    /// Whether `r` is one of the rows.
    pub fn has(&self, r: Row) -> bool {
        match r {
            Row::Lut => self.lut,
            Row::Subtitles => self.subtitles,
            Row::Text(i) => self.texts.contains(&i),
            Row::Picture(i) => self.pictures.contains(&i),
            Row::Overlap(i) => self.overlaps.contains(&i),
            Row::Crop => false,
            Row::Frame => self.frame,
            Row::Scale => self.scale,
            Row::Move => self.moved,
            Row::Fade => self.fade,
            Row::Vignette => self.vignette,
            // the sound rows are ordered apart from the picture rows
            Row::Volume | Row::Clean | Row::Unknown => false,
        }
    }
}

impl Row {
    /// True for the rows of the sound group (Volume, Clean audio).
    pub fn is_sound(self) -> bool {
        matches!(self, Row::Volume | Row::Clean)
    }

    /// True for the picture rows that act on the picture itself (Crop, Change aspect, Scale,
    /// Move, Fade): they have a place in the default sequence, see [`FIXED`].
    pub fn is_fixed(self) -> bool {
        FIXED.contains(&self)
    }

    /// True for a row drawn on the frame (a text, a picture item, an overlap, the subtitle
    /// lines).
    pub fn is_drawn(self) -> bool {
        matches!(
            self,
            Row::Text(_) | Row::Picture(_) | Row::Overlap(_) | Row::Subtitles
        )
    }
}

/// The picture rows that act on the picture, top first, in the order the picture has been built
/// since 1.5.0: the fade is applied last, before it the vignette (4.1.0), then the frame (the
/// background under the picture); the picture is moved and scaled first (Apply LUT sits below
/// Scale, see [`legacy`], so by default it is applied before the vignette).
pub const FIXED: [Row; 5] = [Row::Fade, Row::Vignette, Row::Frame, Row::Move, Row::Scale];

/// The place of a fixed row in [`FIXED`] (0 = the top).
fn rank(r: Row) -> Option<usize> {
    FIXED.iter().position(|x| *x == r)
}

/// The default order of the picture group, top first: the flat texts (the later item on top),
/// then the subtitle lines, then the picture items (the later on top) as the order of 2.0.4 and
/// before, then the picture rows in [`FIXED`] order with the Apply LUT between Scale and Crop (it
/// is in the clip's own chain, under the frame, Scale and Move and over the Crop). A clip with
/// this order is drawn exactly as in the older versions.
pub fn legacy(p: &Present) -> Vec<Row> {
    let mut v: Vec<Row> = p.texts.iter().rev().map(|i| Row::Text(*i)).collect();
    if p.subtitles {
        v.push(Row::Subtitles);
    }
    v.extend(p.overlaps.iter().rev().map(|i| Row::Overlap(*i)));
    v.extend(p.pictures.iter().rev().map(|i| Row::Picture(*i)));
    for r in FIXED {
        if p.has(r) {
            v.push(r);
        }
    }
    if p.lut && !v.contains(&Row::Lut) {
        v.push(Row::Lut);
    }
    v
}

/// The order of a clip: `stored` (what the user chose) restricted to the rows the clip has;
/// the Apply LUT, texts, pictures and lines it has that are not stored (new ones) go on top, in
/// the legacy order, and a Crop, Change aspect, Scale, Move or Fade that is not stored takes its
/// place in the default sequence (a new effect never changes how the others are drawn). With
/// nothing stored it is the legacy order.
pub fn resolve(stored: &[Row], p: &Present) -> Vec<Row> {
    if stored.is_empty() {
        return legacy(p);
    }
    let mut kept: Vec<Row> = Vec::new();
    for r in stored {
        if p.has(*r) && !kept.contains(r) {
            kept.push(*r);
        }
    }
    let mut out: Vec<Row> = legacy(p)
        .into_iter()
        .filter(|r| !r.is_fixed() && !kept.contains(r))
        .collect();
    out.extend(kept);
    for r in FIXED {
        if !p.has(r) || out.contains(&r) {
            continue;
        }
        let k = rank(r);
        // above the first fixed row that the default sequence puts lower; else at the bottom
        match out.iter().position(|x| rank(*x) > k) {
            Some(i) => out.insert(i, r),
            None => out.push(r),
        }
    }
    out
}

/// Whether `order` is the form of the 2.1.0 overlay stage: the rows that act on the picture
/// are in the default sequence at the bottom and everything above them is a movable row. Such a
/// clip is drawn by the 2.1.0 overlay stage; any other order that is not the default one is
/// built step by step (`render/steps.rs`, ADR-224).
pub fn overlay_form(order: &[Row]) -> bool {
    let first = order.iter().position(|r| r.is_fixed());
    let Some(first) = first else { return true };
    let tail = &order[first..];
    tail.iter().all(|r| r.is_fixed()) && tail.windows(2).all(|w| rank(w[0]) < rank(w[1]))
}

/// Whether a clip with this (not default) order needs the step builder.
pub fn needs_steps(order: &[Row]) -> bool {
    !order.is_empty() && !overlay_form(order)
}

/// What to store for `order`: nothing when it is the legacy order (such a clip is drawn
/// exactly as in the older versions).
pub fn to_store(order: Vec<Row>, p: &Present) -> Vec<Row> {
    if order == legacy(p) {
        Vec::new()
    } else {
        order
    }
}

/// Whether the order of a clip differs from the legacy one, so that it is drawn by the
/// overlay stage.
pub fn is_changed(stored: &[Row], p: &Present) -> bool {
    !stored.is_empty() && resolve(stored, p) != legacy(p)
}

/// The order after moving `row` one place up (`up`) or down; `None` when it is not in the list
/// or already at that end.
pub fn moved(order: &[Row], row: Row, up: bool) -> Option<Vec<Row>> {
    let i = order.iter().position(|r| *r == row)?;
    let j = if up {
        i.checked_sub(1)?
    } else {
        (i + 1 < order.len()).then_some(i + 1)?
    };
    let mut v = order.to_vec();
    v.swap(i, j);
    Some(v)
}

/// The order after dragging `row` to `to` (an index in the list).
pub fn dragged(order: &[Row], row: Row, to: usize) -> Option<Vec<Row>> {
    let i = order.iter().position(|r| *r == row)?;
    let mut v = order.to_vec();
    let r = v.remove(i);
    v.insert(to.min(v.len()), r);
    (v != order).then_some(v)
}

/// A short name for the undo label ("LUT", "text", "picture", "subtitles").
pub fn noun(r: Row) -> &'static str {
    match r {
        Row::Lut => "LUT",
        Row::Text(_) => "text",
        Row::Picture(_) => "picture",
        Row::Subtitles => "subtitles",
        Row::Volume => "Volume",
        Row::Clean => "Clean audio",
        Row::Overlap(_) => "overlap",
        Row::Crop => "Crop",
        Row::Frame => "Change aspect",
        Row::Scale => "Scale",
        Row::Move => "Move effect",
        Row::Fade => "Fade",
        Row::Vignette => "Vignette",
        Row::Unknown => "row",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Present {
        Present {
            lut: true,
            texts: vec![1, 2],
            pictures: vec![5],
            subtitles: true,
            ..Default::default()
        }
    }

    fn all() -> Present {
        Present {
            lut: true,
            texts: vec![1],
            pictures: vec![5],
            overlaps: vec![7],
            subtitles: true,
            frame: true,
            scale: true,
            moved: true,
            fade: true,
            vignette: true,
        }
    }

    // covers: REQ-320
    #[test]
    fn the_default_order_is_the_build_of_the_older_versions() {
        use Row::*;
        assert_eq!(
            legacy(&all()),
            vec![
                Text(1),
                Subtitles,
                Overlap(7),
                Picture(5),
                Fade,
                Vignette,
                Frame,
                Move,
                Scale,
                Lut
            ]
        );
        // Apply LUT is below Scale: the last row (Crop was removed in 2.3.0)
        assert_eq!(legacy(&all()).last(), Some(&Lut));
        let only_overlap = Present {
            overlaps: vec![3],
            ..Default::default()
        };
        assert_eq!(legacy(&only_overlap), vec![Overlap(3)]);
        assert!(!only_overlap.is_empty());
        // nothing stored: the default, never "changed"
        assert_eq!(resolve(&[], &all()), legacy(&all()));
        assert!(!is_changed(&legacy(&all()), &all()));
        assert!(to_store(legacy(&all()), &all()).is_empty());
    }

    // covers: REQ-320, REQ-321
    #[test]
    fn a_new_picture_row_takes_its_place_in_the_default_sequence_and_a_2_1_0_order_keeps_its_look()
    {
        use Row::*;
        // 2.1.0 stored a LUT above a text: the rows that act on the picture stay below them
        let stored = [Lut, Text(1)];
        let present = Present {
            lut: true,
            texts: vec![1],
            scale: true,
            fade: true,
            ..Default::default()
        };
        let o = resolve(&stored, &present);
        assert_eq!(o, vec![Lut, Text(1), Fade, Scale]);
        assert!(overlay_form(&o) && !needs_steps(&o));
        // a Move added later goes between Fade... and Scale, not on top
        let more = Present {
            moved: true,
            ..present.clone()
        };
        assert_eq!(resolve(&o, &more), vec![Lut, Text(1), Fade, Move, Scale]);
        // a Frame above Scale... below Move is a built order of its own (not the 2.1.0 form)
        let swapped = vec![Text(1), Scale, Frame];
        assert!(needs_steps(&swapped) && !overlay_form(&swapped));
        assert!(needs_steps(&[Scale, Fade]));
        assert!(!needs_steps(&[]) && !needs_steps(&[Text(1), Lut]));
        // a drawn row below a fixed one is not the overlay form
        assert!(needs_steps(&[Fade, Text(1)]));
        assert!(Text(1).is_drawn() && Subtitles.is_drawn() && !Lut.is_drawn());
        assert!(Frame.is_fixed() && !Lut.is_fixed() && !Crop.is_fixed());
        assert!(Overlap(2).is_drawn());
    }

    // covers: REQ-322, REQ-331
    #[test]
    fn the_new_rows_have_names_in_the_file() {
        for r in [
            Row::Crop,
            Row::Frame,
            Row::Scale,
            Row::Move,
            Row::Fade,
            Row::Overlap(12),
        ] {
            assert_eq!(Row::parse(&r.name()), r);
        }
        assert_eq!(Row::Overlap(12).name(), "overlap:12");
        assert_eq!(Row::parse("overlap:x"), Row::Unknown);
        assert_eq!(noun(Row::Overlap(1)), "overlap");
        assert_eq!(Row::Crop.name(), "crop");
        assert_eq!(noun(Row::Frame), "Change aspect");
        assert_eq!(noun(Row::Fade), "Fade");
        assert_eq!(noun(Row::Scale), "Scale");
        assert_eq!(noun(Row::Crop), "Crop");
        assert_eq!(noun(Row::Move), "Move effect");
    }

    #[test]
    fn legacy_order_is_texts_lines_pictures_lut_from_the_top() {
        // covers: REQ-305
        assert_eq!(
            legacy(&p()),
            vec![
                Row::Text(2),
                Row::Text(1),
                Row::Subtitles,
                Row::Picture(5),
                Row::Lut
            ]
        );
        assert!(legacy(&Present::default()).is_empty());
        assert!(Present::default().is_empty() && !p().is_empty());
    }

    #[test]
    fn nothing_stored_is_the_legacy_order_and_it_is_never_changed() {
        // covers: REQ-311
        assert_eq!(resolve(&[], &p()), legacy(&p()));
        assert!(!is_changed(&[], &p()));
        assert!(!is_changed(&legacy(&p()), &p()));
        assert!(to_store(legacy(&p()), &p()).is_empty());
    }

    #[test]
    fn a_stored_order_wins_new_rows_go_on_top_and_gone_rows_are_dropped() {
        // covers: REQ-304
        let stored = [Row::Lut, Row::Text(1), Row::Text(9)];
        let present = Present {
            lut: true,
            texts: vec![1, 3],
            ..Default::default()
        };
        assert_eq!(
            resolve(&stored, &present),
            vec![Row::Text(3), Row::Lut, Row::Text(1)]
        );
        assert!(is_changed(&stored, &present));
        // duplicates and unknown rows are ignored
        let odd = [Row::Unknown, Row::Lut, Row::Lut];
        assert_eq!(
            resolve(&odd, &present),
            vec![Row::Text(3), Row::Text(1), Row::Lut]
        );
    }

    #[test]
    fn moving_swaps_one_place_and_stops_at_the_ends() {
        // covers: REQ-304
        let o = vec![Row::Text(1), Row::Lut, Row::Subtitles];
        assert_eq!(
            moved(&o, Row::Lut, true),
            Some(vec![Row::Lut, Row::Text(1), Row::Subtitles])
        );
        assert_eq!(
            moved(&o, Row::Lut, false),
            Some(vec![Row::Text(1), Row::Subtitles, Row::Lut])
        );
        assert_eq!(moved(&o, Row::Text(1), true), None);
        assert_eq!(moved(&o, Row::Subtitles, false), None);
        assert_eq!(moved(&o, Row::Text(7), true), None);
        assert_eq!(
            dragged(&o, Row::Subtitles, 0),
            Some(vec![Row::Subtitles, Row::Text(1), Row::Lut])
        );
        assert_eq!(dragged(&o, Row::Text(1), 0), None);
        assert_eq!(dragged(&o, Row::Text(7), 0), None);
        assert_eq!(noun(Row::Lut), "LUT");
        assert_eq!(noun(Row::Text(1)), "text");
        assert_eq!(noun(Row::Picture(1)), "picture");
        assert_eq!(noun(Row::Subtitles), "subtitles");
        assert_eq!(noun(Row::Unknown), "row");
    }

    #[test]
    fn rows_are_written_as_names_and_damaged_names_are_unknown() {
        // covers: REQ-311
        for r in [Row::Lut, Row::Subtitles, Row::Text(12), Row::Picture(3)] {
            assert_eq!(Row::parse(&r.name()), r);
            let j = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Row>(&j).unwrap(), r);
        }
        for bad in ["", "text:", "text:x", "picture:-1", "mystery", "Lut"] {
            assert_eq!(Row::parse(bad), Row::Unknown, "{bad}");
        }
        assert_eq!(Row::Unknown.name(), "unknown");
        assert_eq!(serde_json::from_str::<Row>("42").unwrap(), Row::Unknown);
        assert_eq!(serde_json::from_str::<Row>("[1,2]").unwrap(), Row::Unknown);
        assert_eq!(serde_json::from_str::<Row>("null").unwrap(), Row::Unknown);
    }
}
