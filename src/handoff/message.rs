// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The message of a hand-off: a version, a kind and a token, nothing else. Pure.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The longest message file read.
pub const MAX_BYTES: u64 = 4096;
/// The version of the protocol.
pub const VERSION: u8 = 1;
/// The length of a token in hexadecimal characters.
pub const TOKEN_LEN: usize = 16;

/// What the payload is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Picture,
    Lut,
}

impl Kind {
    /// The extension of the payload file.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Picture => "png",
            Kind::Lut => "cube",
        }
    }
}

/// A message. The token links a LUT to the frame it was made from; it is no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub v: u8,
    pub kind: Kind,
    pub token: String,
}

/// Whether `t` is a token: 16 lowercase hexadecimal characters, so that it is always a safe
/// file name.
pub fn token_ok(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A token not used before: from the process, the time and a counter.
pub fn new_token() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut h = Sha256::new();
    h.update(std::process::id().to_le_bytes());
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    h.update(now.map_or(0, |d| d.as_nanos()).to_le_bytes());
    h.update(COUNT.fetch_add(1, Ordering::SeqCst).to_le_bytes());
    h.finalize()
        .iter()
        .take(TOKEN_LEN / 2)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Message {
    pub fn new(kind: Kind, token: String) -> Message {
        Message {
            v: VERSION,
            kind,
            token,
        }
    }

    /// The name of the message file.
    pub fn file_name(&self) -> String {
        format!("{}.json", self.token)
    }

    /// The name of the file it speaks of.
    pub fn payload_name(&self) -> String {
        format!("{}.{}", self.token, self.kind.extension())
    }

    /// The message in `bytes`; `None` for anything else.
    pub fn parse(bytes: &[u8]) -> Option<Message> {
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let m: Message = serde_json::from_slice(bytes).ok()?;
        (m.v == VERSION && token_ok(&m.token)).then_some(m)
    }

    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}
