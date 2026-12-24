//! Internal test helpers. Compiled only for tests; not part of the
//! public API.

#![cfg(test)]
#![allow(dead_code, clippy::expect_used)]

use alloc::string::String;
use alloc::vec::Vec;

use marlin_field::{FieldState, Invalid, RawCode};
use marlin_nmea_envelope::RawSentence;

use crate::shared_types::MSG_TYPE_BITS;
use crate::{Dimensions, ShipType};

/// The invalid field state for an undefined wire code, as a decoder
/// test expects it.
pub(crate) fn undefined(raw: i64) -> Invalid {
    Invalid::Undefined(RawCode(raw))
}

/// A text field holding `s`, as a decoder test expects it.
pub(crate) fn text(s: &str) -> FieldState<String> {
    FieldState::Value(String::from(s))
}

/// A ship type field holding the Table 51 `code`, as a decoder test
/// expects it.
pub(crate) fn ship_type(code: u8) -> FieldState<ShipType> {
    FieldState::Value(ShipType::from_code(code).expect("a code from 1 to 99"))
}

/// Dimensions with every member not available: the virtual-AtoN and
/// all-zero extent.
pub(crate) fn dimensions_not_available() -> Dimensions {
    Dimensions {
        to_bow_m: FieldState::NotAvailable,
        to_stern_m: FieldState::NotAvailable,
        to_port_m: FieldState::NotAvailable,
        to_starboard_m: FieldState::NotAvailable,
    }
}

/// Parse a complete sentence byte slice into a [`RawSentence`]. Panics
/// on invalid input — test callers must only pass well-formed bytes.
pub(crate) fn parse_raw(bytes: &[u8]) -> RawSentence<'_> {
    marlin_nmea_envelope::parse(bytes).expect("test fixture should be envelope-valid")
}

/// Build an AIVDM sentence with the given wrapper fields and XOR
/// checksum computed over the body. Used for wrapper-parsing tests.
pub(crate) fn build_aivdm(
    fragment_count: u8,
    fragment_number: u8,
    sequential_id: Option<u8>,
    channel: Option<u8>,
    payload: &[u8],
    fill_bits: u8,
) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"AIVDM,");
    push_u8(&mut body, fragment_count);
    body.push(b',');
    push_u8(&mut body, fragment_number);
    body.push(b',');
    if let Some(id) = sequential_id {
        push_u8(&mut body, id);
    }
    body.push(b',');
    if let Some(ch) = channel {
        body.push(ch);
    }
    body.push(b',');
    body.extend_from_slice(payload);
    body.push(b',');
    push_u8(&mut body, fill_bits);
    build_from_body(b"!", &body)
}

/// Build a sentence with an arbitrary start delimiter and address.
/// Useful for negative-case tests that need non-AIS addresses.
pub(crate) fn build_with_address(start: &[u8], address: &[u8], fields: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(address.len() + 1 + fields.len());
    body.extend_from_slice(address);
    if !fields.is_empty() {
        body.push(b',');
        body.extend_from_slice(fields);
    }
    build_from_body(start, &body)
}

/// Build `\<content>*<HH>\`: a TAG block with a valid checksum, to put in
/// front of a sentence.
pub(crate) fn tag_block(content: &[u8]) -> Vec<u8> {
    let mut out = build_from_body(b"\\", content);
    out.push(b'\\');
    out
}

fn build_from_body(start: &[u8], body: &[u8]) -> Vec<u8> {
    let cksum = body.iter().fold(0u8, |acc, &b| acc ^ b);
    let mut out = Vec::with_capacity(body.len() + start.len() + 3);
    out.extend_from_slice(start);
    out.extend_from_slice(body);
    out.push(b'*');
    for nibble in [cksum >> 4, cksum & 0x0F] {
        out.push(if nibble < 10 {
            b'0' + nibble
        } else {
            b'A' + (nibble - 10)
        });
    }
    out
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    if v >= 100 {
        buf.push(b'0' + v / 100);
    }
    if v >= 10 {
        buf.push(b'0' + (v / 10) % 10);
    }
    buf.push(b'0' + v % 10);
}

/// Bit-packing writer — the inverse of [`crate::BitReader`]. Used by
/// tests to construct synthetic AIS payloads with specific field
/// values (sentinels, boundaries, etc.).
pub(crate) struct BitWriter {
    bits: Vec<u8>,
    total_bits: usize,
}

impl BitWriter {
    pub(crate) fn new() -> Self {
        Self {
            bits: Vec::new(),
            total_bits: 0,
        }
    }

    /// Append `n` bits of `value`, MSB-first.
    // `byte_idx` is pushed into range just above the index.
    #[allow(clippy::indexing_slicing)]
    pub(crate) fn u(&mut self, n: usize, value: u64) {
        for i in 0..n {
            let bit = ((value >> (n - 1 - i)) & 1) as u8;
            let byte_idx = self.total_bits / 8;
            let bit_in_byte = 7 - (self.total_bits % 8);
            if byte_idx >= self.bits.len() {
                self.bits.push(0);
            }
            self.bits[byte_idx] |= bit << bit_in_byte;
            self.total_bits += 1;
        }
    }

    /// Append `n` bits of a signed value using two's-complement at width `n`.
    #[allow(clippy::cast_sign_loss)]
    pub(crate) fn i(&mut self, n: usize, value: i64) {
        let mask: u64 = if n >= 64 { u64::MAX } else { (1u64 << n) - 1 };
        let u_val = (value as u64) & mask;
        self.u(n, u_val);
    }

    pub(crate) fn b(&mut self, v: bool) {
        self.u(1, u64::from(v));
    }

    pub(crate) fn finish(self) -> (Vec<u8>, usize) {
        (self.bits, self.total_bits)
    }
}

/// A payload of `total_bits` bits with `msg_type` in its first six and
/// zero in the rest. A body decoder is given one of another message
/// type, or one of its own type that is cut short.
pub(crate) fn payload_of_type(msg_type: u8, total_bits: usize) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.u(MSG_TYPE_BITS, u64::from(msg_type));
    let mut remaining = total_bits - MSG_TYPE_BITS;
    while remaining > 0 {
        let n = remaining.min(64);
        w.u(n, 0);
        remaining -= n;
    }
    w.finish()
}

/// Armor a dense bit buffer into AIVDM payload characters — the inverse
/// of [`crate::armor::decode`]. Returns the payload and the fill-bit
/// count the wrapper would declare (zero-padded to a 6-bit boundary).
/// Lets a Rust test pin the armored form of a `BitWriter` payload so the
/// Python unit tests can reuse the same bits.
// `pos < total_bits` bounds the index; the fill count is at most 5.
#[allow(clippy::cast_possible_truncation, clippy::indexing_slicing)]
pub(crate) fn armor_encode(bits: &[u8], total_bits: usize) -> (Vec<u8>, u8) {
    let chars = total_bits.div_ceil(6);
    let fill_bits = (chars * 6 - total_bits) as u8;
    let mut out = Vec::with_capacity(chars);
    for c in 0..chars {
        let mut v = 0u8;
        for k in 0..6 {
            let pos = c * 6 + k;
            let bit = if pos < total_bits {
                (bits[pos / 8] >> (7 - pos % 8)) & 1
            } else {
                0
            };
            v = (v << 1) | bit;
        }
        out.push(if v < 40 { v + 0x30 } else { v + 0x38 });
    }
    (out, fill_bits)
}

/// Append `chars` six-bit characters of `text` to the writer, padding
/// with `@` (value 0) when `text` is shorter. Inverse of
/// [`crate::BitReader::string`]: ASCII 64..=95 map to 0..=31, ASCII
/// 32..=63 map to themselves.
pub(crate) fn write_ais_str(w: &mut BitWriter, text: &[u8], chars: usize) {
    for i in 0..chars {
        let c = text.get(i).copied().unwrap_or(b'@');
        let v = if c >= 64 { c - 64 } else { c };
        w.u(6, u64::from(v));
    }
}

/// A Type 5 message for `mmsi`, armored and split into two fragment
/// payloads. Returns the first payload, the second payload and the fill
/// bits of the second.
pub(crate) fn type5_fragments(mmsi: u32) -> (Vec<u8>, Vec<u8>, u8) {
    let mut w = BitWriter::new();
    w.u(6, 5);
    w.u(2, 0);
    w.u(30, u64::from(mmsi));
    for _ in 0..6 {
        w.u(64, 0);
    }
    w.u(2, 0);
    let (bits, total_bits) = w.finish();
    let (payload, fill_bits) = armor_encode(&bits, total_bits);
    let (first, second) = payload.split_at(payload.len() / 2);
    (first.to_vec(), second.to_vec(), fill_bits)
}
