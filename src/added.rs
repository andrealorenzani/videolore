// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The audio tracks a clip plays besides its main one (REQ-386, REQ-387): each is mixed
//! into the clip's sound or written as an audio stream of its own, with a volume of its own.

use serde::{Deserialize, Deserializer, Serialize};

/// Most added tracks of one clip.
pub const MAX_ADDED: usize = 8;

/// One added track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct AddedTrack {
    /// The ordinal among the file's audio streams.
    pub ordinal: u8,
    /// Written as its own stream (not mixed into the clip's sound).
    #[serde(default)]
    pub separate: bool,
    /// 0 to 100 %.
    #[serde(default = "full")]
    pub volume: u8,
}

fn full() -> u8 {
    100
}

/// The added tracks of a clip, in the order of the popup; at most [`MAX_ADDED`], each track
/// once. A small fixed array, so that a clip stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AddedTracks {
    len: u8,
    items: [AddedTrack; MAX_ADDED],
}

impl AddedTracks {
    pub fn as_slice(&self) -> &[AddedTrack] {
        &self.items[..usize::from(self.len)]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = AddedTrack> + '_ {
        self.as_slice().iter().copied()
    }

    pub fn get(&self, ordinal: u8) -> Option<AddedTrack> {
        self.iter().find(|t| t.ordinal == ordinal)
    }

    /// Adds a track or changes the one with the same ordinal (which keeps its place); the
    /// volume is limited to 100 %. False when there is no room.
    pub fn set(&mut self, mut track: AddedTrack) -> bool {
        track.volume = track.volume.min(100);
        let len = usize::from(self.len);
        if let Some(t) = self.items[..len]
            .iter_mut()
            .find(|t| t.ordinal == track.ordinal)
        {
            *t = track;
            return true;
        }
        if len == MAX_ADDED {
            return false;
        }
        self.items[len] = track;
        self.len += 1;
        true
    }

    /// Keeps the tracks `keep` accepts, in order.
    pub fn retain(&mut self, keep: impl Fn(&AddedTrack) -> bool) {
        let mut next = AddedTracks::default();
        for t in self.iter().filter(|t| keep(t)) {
            next.set(t);
        }
        *self = next;
    }

    pub fn remove(&mut self, ordinal: u8) {
        self.retain(|t| t.ordinal != ordinal);
    }
}

impl Serialize for AddedTracks {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(s)
    }
}

impl<'de> Deserialize<'de> for AddedTracks {
    /// A repeated ordinal keeps the later entry; entries past the limit are left out.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<AddedTracks, D::Error> {
        let v = Vec::<AddedTrack>::deserialize(d)?;
        let mut out = AddedTracks::default();
        for t in v {
            out.set(t);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ordinal: u8, separate: bool, volume: u8) -> AddedTrack {
        AddedTrack {
            ordinal,
            separate,
            volume,
        }
    }

    // covers: REQ-386
    #[test]
    fn tracks_are_unique_limited_and_keep_their_order() {
        let mut a = AddedTracks::default();
        assert!(a.is_empty());
        for i in 1..=8 {
            assert!(a.set(t(i, false, 200)));
        }
        assert!(!a.set(t(9, false, 100)), "no room");
        assert!(a.set(t(3, true, 40)), "a change needs no room");
        assert_eq!(a.get(3), Some(t(3, true, 40)));
        assert_eq!(a.get(1).unwrap().volume, 100, "limited");
        assert_eq!(a.as_slice()[2].ordinal, 3);
        a.remove(3);
        assert_eq!((a.as_slice().len(), a.get(3)), (7, None));
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<AddedTracks>(&json).unwrap(), a);
        let dup: AddedTracks =
            serde_json::from_str(r#"[{"ordinal":1},{"ordinal":1,"volume":5}]"#).unwrap();
        assert_eq!(dup.as_slice(), [t(1, false, 5)]);
    }
}
