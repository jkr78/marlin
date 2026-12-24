//! Internal test helpers for `marlin-nmea-0183`. Only compiled for
//! tests; not part of the published API.

#![cfg(test)]
#![allow(dead_code, clippy::expect_used)]

use alloc::vec::Vec;

use marlin_field::{FieldState, Invalid, RawCode};
use marlin_nmea_envelope::RawSentence;

/// The invalid state of a field whose text the decoder could not read,
/// for assertions across fields of different types.
pub(crate) fn unparsable<T>() -> FieldState<T> {
    FieldState::Invalid(Invalid::Unparsable)
}

/// The invalid state of a field with `byte` where the decoder reads a
/// letter and the standard defines another, for assertions across
/// fields of different types.
pub(crate) fn undefined<T>(byte: u8) -> FieldState<T> {
    FieldState::Invalid(Invalid::Undefined(RawCode(byte.into())))
}

/// Parse a byte slice containing one complete sentence into a typed
/// `RawSentence`. Panics if the envelope rejects the bytes — test
/// callers should only pass well-formed input.
pub(crate) fn parse_raw(bytes: &[u8]) -> RawSentence<'_> {
    marlin_nmea_envelope::parse(bytes).expect("test fixture should be envelope-valid")
}

/// Build a minimal sentence around `body` (add `$`, compute checksum,
/// append `*HH`) and return the owned bytes. Use with [`parse_raw`]:
///
/// ```ignore
/// let bytes = build(b"INHDT,123.4,T");
/// let raw = parse_raw(&bytes);
/// let hdt = decode_hdt(&raw).unwrap();
/// ```
pub(crate) fn build(body: &[u8]) -> Vec<u8> {
    with_checksum(b'$', body)
}

/// Build `\<content>*<HH>\`: a TAG block with a valid checksum, to put in
/// front of a sentence.
pub(crate) fn tag_block(content: &[u8]) -> Vec<u8> {
    let mut out = with_checksum(b'\\', content);
    out.push(b'\\');
    out
}

/// `<start><body>*<HH>`, `HH` being the XOR of `body` in upper-case hex.
fn with_checksum(start: u8, body: &[u8]) -> Vec<u8> {
    let cksum = body.iter().fold(0u8, |acc, &b| acc ^ b);
    let mut out = Vec::with_capacity(body.len().saturating_add(4));
    out.push(start);
    out.extend_from_slice(body);
    out.push(b'*');
    for nib in [cksum >> 4, cksum & 0x0F] {
        out.push(if nib < 10 {
            b'0' + nib
        } else {
            b'A' + (nib - 10)
        });
    }
    out
}
