use core::mem::size_of;

use alloc::vec::Vec;

use crate::error::KlvDecodeError;

/// Encode a BER length: short form (`len < 128`) is one byte; long form is `0x80 | n`
/// followed by `n` big-endian length bytes (minimal, no leading zeros).
// `len < 0x80` in the short-form branch; `significant.len() <= size_of::<usize>()`
// in the long-form branch — both casts to u8 are provably in range.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn ber_encode_len(len: usize, out: &mut Vec<u8>) {
    if len < 0x80 {
        out.push(len as u8);
        return;
    }
    let bytes = len.to_be_bytes();
    let first = bytes
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(bytes.len() - 1);
    let significant = bytes.get(first..).unwrap_or(&[]);
    out.push(0x80 | significant.len() as u8);
    out.extend_from_slice(significant);
}

/// Append `tag` as BER-OID in the fewest bytes: seven bits to a byte, the most
/// significant group first, the top bit set on every byte but the last. A tag below
/// 128 is one byte; a `u32` takes five at most.
// Each group is masked to seven bits, so the cast to u8 is in range.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn ber_oid_encode(tag: u32, out: &mut Vec<u8>) {
    let groups = (u32::BITS - tag.leading_zeros()).div_ceil(7).max(1);
    for group in (0..groups).rev() {
        let bits = ((tag >> (group * 7)) & 0x7F) as u8;
        out.push(if group == 0 { bits } else { bits | 0x80 });
    }
}

/// Append one `(tag, value)` item: the BER-OID tag, the BER length, the value bytes.
pub(crate) fn push_item(tag: u32, value: &[u8], out: &mut Vec<u8>) {
    ber_oid_encode(tag, out);
    ber_encode_len(value.len(), out);
    out.extend_from_slice(value);
}

/// Decode a BER-OID tag at `offset`. Returns `(tag, next_offset)`.
///
/// The tag is read from its first byte on, and the first thing wrong with it
/// decides: a first byte of `0x80`, which is padding, or a number above `u32::MAX`
/// is [`KlvDecodeError::BadTag`]; an input that ends inside the tag is
/// [`KlvDecodeError::Truncated`]. The number is above `u32::MAX` from the byte
/// that leaves no room for the group its top bit announces, so a tag that is
/// both too large and cut off is `BadTag` when the bytes present already show it.
pub(crate) fn ber_oid_decode(input: &[u8], offset: usize) -> Result<(u32, usize), KlvDecodeError> {
    let mut tag: u32 = 0;
    let mut next = offset;
    loop {
        let byte = *input.get(next).ok_or(KlvDecodeError::Truncated {
            offset: next,
            needed: 1,
            available: input.len().saturating_sub(next),
        })?;
        // A leading group of zeros.
        if next == offset && byte == 0x80 {
            return Err(KlvDecodeError::BadTag { offset });
        }
        // There is room for the group: the check below held for the byte before.
        tag = (tag << 7) | u32::from(byte & 0x7F);
        next += 1;
        if byte & 0x80 == 0 {
            return Ok((tag, next));
        }
        // Another group follows, and the number has no room for it.
        if tag > u32::MAX >> 7 {
            return Err(KlvDecodeError::BadTag { offset });
        }
    }
}

/// Decode a BER length at `offset`. Returns `(length, next_offset)`.
pub(crate) fn ber_decode_len(
    input: &[u8],
    offset: usize,
) -> Result<(usize, usize), KlvDecodeError> {
    let first = *input.get(offset).ok_or(KlvDecodeError::Truncated {
        offset,
        needed: 1,
        available: input.len().saturating_sub(offset),
    })?;
    if first < 0x80 {
        return Ok((first as usize, offset + 1));
    }
    let n = (first & 0x7F) as usize;
    if n == 0 || n > size_of::<usize>() {
        return Err(KlvDecodeError::LengthOverflow);
    }
    let bytes = read_bytes(input, offset + 1, n)?;
    let mut value: usize = 0;
    for b in bytes {
        value = (value << 8) | (*b as usize);
    }
    Ok((value, offset + 1 + n))
}

/// Borrow `input[start..start + len]` or report exactly how many bytes were missing.
pub(crate) fn read_bytes(input: &[u8], start: usize, len: usize) -> Result<&[u8], KlvDecodeError> {
    let end = start
        .checked_add(len)
        .ok_or(KlvDecodeError::LengthOverflow)?;
    input.get(start..end).ok_or(KlvDecodeError::Truncated {
        offset: start,
        needed: len,
        available: input.len().saturating_sub(start),
    })
}

/// Fixed-width big-endian readers for typed tag values. `None` when the value is not the
/// field's width; the caller decides what a wrong-length item means for its tag.
pub(crate) fn read_u8(v: &[u8]) -> Option<u8> {
    match v {
        [b] => Some(*b),
        _ => None,
    }
}

pub(crate) fn read_u16(v: &[u8]) -> Option<u16> {
    v.try_into().ok().map(u16::from_be_bytes)
}

pub(crate) fn read_i16(v: &[u8]) -> Option<i16> {
    v.try_into().ok().map(i16::from_be_bytes)
}

pub(crate) fn read_u32(v: &[u8]) -> Option<u32> {
    v.try_into().ok().map(u32::from_be_bytes)
}

pub(crate) fn read_i32(v: &[u8]) -> Option<i32> {
    v.try_into().ok().map(i32::from_be_bytes)
}

pub(crate) fn read_u64(v: &[u8]) -> Option<u64> {
    v.try_into().ok().map(u64::from_be_bytes)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod ber_tests {
    use alloc::vec::Vec;

    use super::*;

    fn oid(tag: u32) -> Vec<u8> {
        let mut out = Vec::new();
        ber_oid_encode(tag, &mut out);
        out
    }

    #[test]
    fn tag_below_128_encodes_as_one_byte() {
        assert_eq!(oid(0), [0x00]);
        assert_eq!(oid(2), [0x02]);
        // ST 0601.8, Figure 6-4.
        assert_eq!(oid(98), [0x62]);
        assert_eq!(oid(127), [0x7F]);
    }

    #[test]
    fn tag_from_128_to_16383_encodes_as_two_bytes() {
        assert_eq!(oid(128), [0x81, 0x00]);
        // ST 0601.19, Item 143.
        assert_eq!(oid(143), [0x81, 0x0F]);
        // ST 0601.8, Figure 6-5.
        assert_eq!(oid(144), [0x81, 0x10]);
        assert_eq!(oid(16_383), [0xFF, 0x7F]);
    }

    #[test]
    fn tag_from_16384_encodes_as_three_bytes() {
        assert_eq!(oid(16_384), [0x81, 0x80, 0x00]);
        // ST 0601.8, Figure 6-6.
        assert_eq!(oid(23_298), [0x81, 0xB6, 0x02]);
    }

    #[test]
    fn largest_tag_encodes_as_five_bytes() {
        assert_eq!(oid(u32::MAX), [0x8F, 0xFF, 0xFF, 0xFF, 0x7F]);
    }

    #[test]
    fn decoded_tag_is_the_encoded_one_at_every_width() {
        for tag in [
            0,
            1,
            127,
            128,
            16_383,
            16_384,
            2_097_151,
            2_097_152,
            268_435_455,
            268_435_456,
            u32::MAX,
        ] {
            let bytes = oid(tag);
            assert_eq!(
                ber_oid_decode(&bytes, 0),
                Ok((tag, bytes.len())),
                "tag {tag}"
            );
        }
    }

    #[test]
    fn decode_tag_starts_at_the_offset_and_stops_after_the_tag() {
        // A length byte, Tag 144, a length byte.
        assert_eq!(ber_oid_decode(&[0x05, 0x81, 0x10, 0x01], 1), Ok((144, 3)));
    }

    #[test]
    fn padded_tag_is_bad_tag() {
        // 80 02 spells Tag 2 with a leading group of zeros.
        assert_eq!(
            ber_oid_decode(&[0x80, 0x02], 0),
            Err(KlvDecodeError::BadTag { offset: 0 })
        );
    }

    #[test]
    fn padded_tag_at_the_end_of_the_input_is_bad_tag() {
        assert_eq!(
            ber_oid_decode(&[0x02, 0x80], 1),
            Err(KlvDecodeError::BadTag { offset: 1 })
        );
    }

    #[test]
    fn tag_one_above_u32_max_is_bad_tag() {
        assert_eq!(
            ber_oid_decode(&[0x90, 0x80, 0x80, 0x80, 0x00], 0),
            Err(KlvDecodeError::BadTag { offset: 0 })
        );
    }

    #[test]
    fn tag_of_six_bytes_is_bad_tag() {
        assert_eq!(
            ber_oid_decode(&[0x81, 0x80, 0x80, 0x80, 0x80, 0x00], 0),
            Err(KlvDecodeError::BadTag { offset: 0 })
        );
    }

    #[test]
    fn tag_above_u32_max_that_the_input_cuts_off_is_bad_tag() {
        // The four bytes already put the number above u32::MAX, whatever follows.
        assert_eq!(
            ber_oid_decode(&[0x90, 0x80, 0x80, 0x80], 0),
            Err(KlvDecodeError::BadTag { offset: 0 })
        );
        assert_eq!(
            ber_oid_decode(&[0xFF, 0xFF, 0xFF, 0xFF], 0),
            Err(KlvDecodeError::BadTag { offset: 0 })
        );
    }

    #[test]
    fn tag_that_may_still_fit_and_that_the_input_cuts_off_is_truncated() {
        // 8F FF FF FF is the start of u32::MAX.
        assert_eq!(
            ber_oid_decode(&[0x8F, 0xFF, 0xFF, 0xFF], 0),
            Err(KlvDecodeError::Truncated {
                offset: 4,
                needed: 1,
                available: 0
            })
        );
    }

    #[test]
    fn input_that_ends_inside_a_tag_is_truncated() {
        assert_eq!(
            ber_oid_decode(&[0x02, 0x81], 1),
            Err(KlvDecodeError::Truncated {
                offset: 2,
                needed: 1,
                available: 0
            })
        );
    }

    #[test]
    fn no_byte_at_the_offset_is_truncated() {
        assert_eq!(
            ber_oid_decode(&[], 0),
            Err(KlvDecodeError::Truncated {
                offset: 0,
                needed: 1,
                available: 0
            })
        );
    }

    #[test]
    fn item_with_a_tag_of_128_or_above_starts_with_its_ber_oid_tag() {
        let mut out = Vec::new();
        // ST 0601.19, Item 136 (Leap Seconds): 30 s.
        push_item(136, &[0x1E], &mut out);
        assert_eq!(out, [0x81, 0x08, 0x01, 0x1E]);
    }

    #[test]
    fn short_form_encodes_single_byte() {
        let mut out = Vec::new();
        ber_encode_len(5, &mut out);
        assert_eq!(out, [0x05]);
    }

    #[test]
    fn short_form_boundary_127_is_single_byte() {
        let mut out = Vec::new();
        ber_encode_len(127, &mut out);
        assert_eq!(out, [0x7F]);
    }

    #[test]
    fn long_form_128_is_two_bytes() {
        let mut out = Vec::new();
        ber_encode_len(128, &mut out);
        assert_eq!(out, [0x81, 0x80]);
    }

    #[test]
    fn long_form_200_is_81_c8() {
        let mut out = Vec::new();
        ber_encode_len(200, &mut out);
        assert_eq!(out, [0x81, 0xC8]);
    }

    #[test]
    fn long_form_300_is_82_01_2c() {
        let mut out = Vec::new();
        ber_encode_len(300, &mut out);
        assert_eq!(out, [0x82, 0x01, 0x2C]);
    }

    #[test]
    fn decode_short_form_returns_value_and_next_offset() {
        let (len, next) = ber_decode_len(&[0x05], 0).expect("short-form length");
        assert_eq!(len, 5);
        assert_eq!(next, 1);
    }

    #[test]
    fn decode_long_form_300_round_trips() {
        let mut buf = Vec::new();
        ber_encode_len(300, &mut buf);
        let (len, next) = ber_decode_len(&buf, 0).expect("long-form length");
        assert_eq!(len, 300);
        assert_eq!(next, 3);
    }

    #[test]
    fn decode_empty_input_is_truncated() {
        let err = ber_decode_len(&[], 0).expect_err("no length byte present");
        assert_eq!(
            err,
            KlvDecodeError::Truncated {
                offset: 0,
                needed: 1,
                available: 0
            }
        );
    }

    #[test]
    fn decode_long_form_missing_length_bytes_is_truncated() {
        // 0x82 promises two length bytes but only one follows.
        let err = ber_decode_len(&[0x82, 0x01], 0).expect_err("missing one length byte");
        assert!(
            matches!(err, KlvDecodeError::Truncated { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn decode_oversized_length_count_is_overflow() {
        // 0x89 => 9 length bytes, more than a usize can hold.
        let err = ber_decode_len(&[0x89, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0)
            .expect_err("9 length bytes overflow usize");
        assert_eq!(err, KlvDecodeError::LengthOverflow);
    }

    #[test]
    fn decode_indefinite_length_is_rejected() {
        // 0x80 = indefinite form, illegal in KLV.
        let err = ber_decode_len(&[0x80], 0).expect_err("indefinite length illegal");
        assert_eq!(err, KlvDecodeError::LengthOverflow);
    }
}
