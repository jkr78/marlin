//! Internal test helpers. Compiled only for tests; not part of the public API.
#![cfg(test)]
#![allow(dead_code, clippy::expect_used)]

use alloc::vec::Vec;

use crate::ber::{ber_encode_len, push_item};
use crate::checksum::bcc;
use crate::st0601::UAS_LS_KEY;

/// Assemble a KLV packet from raw `(tag, value)` items, framing with the UAS LS key,
/// a correct outer BER length, and a correct Tag 1 checksum. Lets negative-case tests
/// place arbitrary tags / wrong lengths without hand-computing the checksum.
pub(crate) struct KlvBuilder {
    items: Vec<u8>,
    after_checksum: Vec<u8>,
}

impl KlvBuilder {
    pub(crate) fn new() -> Self {
        Self {
            items: Vec::new(),
            after_checksum: Vec::new(),
        }
    }

    /// Append Tag 2 (precision timestamp, 8 BE bytes). First item by convention.
    pub(crate) fn timestamp(self, us: u64) -> Self {
        self.tag(2, &us.to_be_bytes())
    }

    /// Append Tag 65 (UAS LS version, 1 byte).
    pub(crate) fn version(self, v: u8) -> Self {
        self.tag(65, &[v])
    }

    /// Append an arbitrary `(tag, value)` item verbatim.
    pub(crate) fn tag(mut self, tag: u32, value: &[u8]) -> Self {
        push_item(tag, value, &mut self.items);
        self
    }

    /// Append bytes verbatim where an item goes: an item written out by hand, so
    /// that its tag is not this crate's own encoding, or bytes that are not one.
    pub(crate) fn raw(mut self, bytes: &[u8]) -> Self {
        self.items.extend_from_slice(bytes);
        self
    }

    /// Append an item after the Tag 1 that [`build`](Self::build) writes, which
    /// then is not the final item. That Tag 1 still holds the correct checksum
    /// for the bytes before it.
    pub(crate) fn after_checksum(mut self, tag: u32, value: &[u8]) -> Self {
        push_item(tag, value, &mut self.after_checksum);
        self
    }

    /// Frame into a complete packet: the items, a Tag 1 with the correct
    /// checksum for the bytes before it, then any `after_checksum` items.
    pub(crate) fn build(self) -> Vec<u8> {
        let value_len = self.items.len() + 4 + self.after_checksum.len();
        let mut out = Vec::new();
        out.extend_from_slice(&UAS_LS_KEY);
        ber_encode_len(value_len, &mut out);
        out.extend_from_slice(&self.items);
        out.push(1);
        out.push(2);
        let checksum = bcc(&out);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&self.after_checksum);
        out
    }

    /// Frame like [`build`] but corrupt the low byte of the Tag 1 it writes: a
    /// `BadChecksum` when that Tag 1 is the final item.
    pub(crate) fn build_bad_checksum(self) -> Vec<u8> {
        let after_checksum_len = self.after_checksum.len();
        let mut out = self.build();
        let low_byte = out.len() - after_checksum_len - 1;
        if let Some(byte) = out.get_mut(low_byte) {
            *byte ^= 0xFF;
        }
        out
    }
}

/// A packet of any key: the key, a correct outer BER length, the value verbatim.
pub(crate) fn raw_packet(key: &[u8; 16], value: &[u8]) -> Vec<u8> {
    let mut out = key.to_vec();
    ber_encode_len(value.len(), &mut out);
    out.extend_from_slice(value);
    out
}
