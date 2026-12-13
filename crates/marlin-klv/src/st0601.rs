use alloc::vec::Vec;

use marlin_field::{FieldState, Invalid};

use crate::ber::{
    ber_decode_len, ber_encode_len, push_item, read_bytes, read_u16, read_u64, read_u8,
};
use crate::checksum::bcc;
use crate::error::{KlvDecodeError, KlvEncodeError};

/// MISB ST 0601 UAS Datalink Local Set 16-byte universal label (SMPTE UL key).
pub const UAS_LS_KEY: [u8; 16] = [
    0x06, 0x0E, 0x2B, 0x34, 0x02, 0x0B, 0x01, 0x01, 0x0E, 0x01, 0x03, 0x01, 0x01, 0x00, 0x00, 0x00,
];

/// MISB ST 0601 UAS Datalink Local Set — the typed core. Every scaled tag is a
/// [`FieldState<f64>`] in engineering units; an omitted tag is `NotAvailable`,
/// the ST 0601 sentinel on a signed tag is `SenderError` with the raw
/// code, and a known tag with the wrong wire length is `Invalid(Unparsable)`
/// with its bytes kept in [`St0601::unknown`]. ST 0601 lets a set carry each
/// of these tags once (requirement ST 0601.13-24), so one that occurs more
/// than once is `Invalid(Unparsable)` too, with every occurrence kept in
/// [`St0601::unknown`]: the decoder does not pick one. Unrecognized 1-byte
/// tags round-trip via [`St0601::unknown`], so broadening the typed set is
/// additive.
///
/// Build one with [`St0601::new`] and assign the fields directly:
/// `set.sensor_latitude_deg = FieldState::Value(60.1768)`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct St0601 {
    /// Tag 2: precision timestamp, microseconds since the UNIX epoch (UTC). Mandatory —
    /// always encoded, always present in a successfully decoded set.
    pub timestamp_us: u64,
    /// Tag 65: UAS LS document version number.
    pub version: FieldState<u8>,
    /// Tag 5: platform heading in degrees (0..=360; u16 on the wire).
    pub platform_heading_deg: FieldState<f64>,
    /// Tag 6: platform pitch in degrees (−20..=20; i16 on the wire, `i16::MIN` is the
    /// sentinel).
    pub platform_pitch_deg: FieldState<f64>,
    /// Tag 7: platform roll in degrees (−50..=50; i16 on the wire, `i16::MIN` is the
    /// sentinel).
    pub platform_roll_deg: FieldState<f64>,
    /// Tag 8: platform true airspeed in m/s (0..=255; u8 on the wire, identity).
    pub platform_true_airspeed_mps: FieldState<f64>,
    /// Tag 13: sensor latitude in degrees WGS84 (−90..=90; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub sensor_latitude_deg: FieldState<f64>,
    /// Tag 14: sensor longitude in degrees WGS84 (−180..=180; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub sensor_longitude_deg: FieldState<f64>,
    /// Tag 15: sensor true altitude in metres MSL (−900..=19000; u16 on the wire).
    pub sensor_true_altitude_m: FieldState<f64>,
    /// Tag 16: sensor horizontal field of view in degrees (0..=180; u16 on the wire).
    pub sensor_horizontal_fov_deg: FieldState<f64>,
    /// Tag 17: sensor vertical field of view in degrees (0..=180; u16 on the wire).
    pub sensor_vertical_fov_deg: FieldState<f64>,
    /// Tag 18: sensor relative azimuth in degrees (0..=360; u32 on the wire).
    pub sensor_relative_azimuth_deg: FieldState<f64>,
    /// Tag 19: sensor relative elevation in degrees (−180..=180, negative = below
    /// horizon; i32 on the wire, `i32::MIN` is the sentinel).
    pub sensor_relative_elevation_deg: FieldState<f64>,
    /// Tag 20: sensor relative roll in degrees (0..=360, clockwise from behind the
    /// camera; u32 on the wire).
    pub sensor_relative_roll_deg: FieldState<f64>,
    /// Tag 21: slant range in metres (0..=5 000 000; u32 on the wire).
    pub slant_range_m: FieldState<f64>,
    /// Tag 22: target width in metres (0..=10 000; u16 on the wire).
    pub target_width_m: FieldState<f64>,
    /// Tag 23: frame center latitude in degrees WGS84 (−90..=90; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub frame_center_latitude_deg: FieldState<f64>,
    /// Tag 24: frame center longitude in degrees WGS84 (−180..=180; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub frame_center_longitude_deg: FieldState<f64>,
    /// Tag 25: frame center elevation in metres MSL (−900..=19000; u16 on the wire).
    pub frame_center_elevation_m: FieldState<f64>,
    /// Tag 40: target location latitude in degrees WGS84 (−90..=90; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub target_location_latitude_deg: FieldState<f64>,
    /// Tag 41: target location longitude in degrees WGS84 (−180..=180; i32 on the
    /// wire, `i32::MIN` is the sentinel).
    pub target_location_longitude_deg: FieldState<f64>,
    /// Tag 42: target location elevation in metres MSL (−900..=19000; u16 on the wire).
    pub target_location_elevation_m: FieldState<f64>,
    /// Tags this crate does not type, preserved verbatim as `(tag, value)` in wire order
    /// and re-emitted on encode after the typed tags. The bytes of a known tag decoded
    /// with the wrong wire length also land here, beside its `Invalid(Unparsable)`
    /// field, and so does every occurrence of a scaled tag or of Tag 65 that
    /// occurs more than once: there once, the tag had the wrong length; more than
    /// once, it was repeated. Unvalidated: such a tag pushed here by hand beside a
    /// field that holds a value or a sender error is emitted twice and decodes as
    /// invalid.
    /// Tag 1 and Tag 2 are never routed here: one that is repeated or has the
    /// wrong length fails the whole decode instead. One pushed here by hand is
    /// emitted beside the item `encode` writes itself, in a packet `decode`
    /// refuses.
    pub unknown: Vec<(u8, Vec<u8>)>,
}

impl St0601 {
    /// A set carrying only the mandatory Tag 2 timestamp: every optional field is
    /// `NotAvailable` and `unknown` is empty.
    #[must_use]
    pub fn new(timestamp_us: u64) -> Self {
        Self {
            timestamp_us,
            version: FieldState::NotAvailable,
            platform_heading_deg: FieldState::NotAvailable,
            platform_pitch_deg: FieldState::NotAvailable,
            platform_roll_deg: FieldState::NotAvailable,
            platform_true_airspeed_mps: FieldState::NotAvailable,
            sensor_latitude_deg: FieldState::NotAvailable,
            sensor_longitude_deg: FieldState::NotAvailable,
            sensor_true_altitude_m: FieldState::NotAvailable,
            sensor_horizontal_fov_deg: FieldState::NotAvailable,
            sensor_vertical_fov_deg: FieldState::NotAvailable,
            sensor_relative_azimuth_deg: FieldState::NotAvailable,
            sensor_relative_elevation_deg: FieldState::NotAvailable,
            sensor_relative_roll_deg: FieldState::NotAvailable,
            slant_range_m: FieldState::NotAvailable,
            target_width_m: FieldState::NotAvailable,
            frame_center_latitude_deg: FieldState::NotAvailable,
            frame_center_longitude_deg: FieldState::NotAvailable,
            frame_center_elevation_m: FieldState::NotAvailable,
            target_location_latitude_deg: FieldState::NotAvailable,
            target_location_longitude_deg: FieldState::NotAvailable,
            target_location_elevation_m: FieldState::NotAvailable,
            unknown: Vec::new(),
        }
    }
}

/// One item of a local set: its tag, its value bytes, and the offset of those
/// bytes in the input.
#[derive(Clone, Copy)]
struct Item<'a> {
    tag: u8,
    value: &'a [u8],
    value_start: usize,
}

/// The items of a local set, in wire order. An item whose length the input cannot
/// back is yielded as its error, and the walk ends there.
#[derive(Clone)]
struct Items<'a> {
    input: &'a [u8],
    offset: usize,
    end: usize,
}

impl<'a> Items<'a> {
    /// The item at the current offset, without moving past it.
    fn peek(&self) -> Result<Item<'a>, KlvDecodeError> {
        let tag = *self
            .input
            .get(self.offset)
            .ok_or(KlvDecodeError::Truncated {
                offset: self.offset,
                needed: 1,
                available: 0,
            })?;
        let (len, value_start) = ber_decode_len(self.input, self.offset + 1)?;
        let value = read_bytes(self.input, value_start, len)?;
        Ok(Item {
            tag,
            value,
            value_start,
        })
    }
}

impl<'a> Iterator for Items<'a> {
    type Item = Result<Item<'a>, KlvDecodeError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.offset >= self.end {
            return None;
        }
        let item = self.peek();
        self.offset = match &item {
            Ok(item) => item.value_start + item.value.len(),
            Err(_) => self.end,
        };
        Some(item)
    }
}

/// A set of tag numbers, one bit per tag.
#[derive(Default)]
struct TagSet([u64; 4]);

impl TagSet {
    /// Add `tag`; `true` when it was not in the set.
    fn insert(&mut self, tag: u8) -> bool {
        let (word, bit) = Self::place(tag);
        // `place` gives a word below 4, so the word is always there.
        let Some(word) = self.0.get_mut(word) else {
            return false;
        };
        let added = *word & bit == 0;
        *word |= bit;
        added
    }

    fn contains(&self, tag: u8) -> bool {
        let (word, bit) = Self::place(tag);
        self.0.get(word).is_some_and(|word| word & bit != 0)
    }

    /// The index of the word that holds `tag`, and the tag's bit in that word.
    fn place(tag: u8) -> (usize, u64) {
        (usize::from(tag >> 6), 1 << (tag & 63))
    }
}

/// Encode a `St0601` set into `out` (appended) in framing order: UAS LS key, outer BER
/// length, Tag 2 (mandatory timestamp), Tag 65, the scaled tags ascending, the
/// preserved unknown tags, and the Tag 1 checksum last. `out` may be non-empty; the
/// checksum covers only this call's bytes.
///
/// A value emits its range-checked count, a sender error the tag's own error
/// indicator; a not-available or unparsable field emits nothing (the bytes of an
/// unparsable field ride in `unknown`). Any other state, or a value outside the tag's
/// range or NaN, is a [`KlvEncodeError`], and `out` is untouched on `Err`.
pub fn encode(set: &St0601, out: &mut Vec<u8>) -> Result<(), KlvEncodeError> {
    let mut items: Vec<u8> = Vec::new();
    // Tag 2 Precision Time Stamp — mandatory, prepended first.
    push_item(2, &set.timestamp_us.to_be_bytes(), &mut items);
    // Tag 65 UAS LS Version.
    match set.version {
        FieldState::Value(version) => push_item(65, &[version], &mut items),
        FieldState::NotAvailable | FieldState::Invalid(Invalid::Unparsable) => {}
        other => {
            return Err(KlvEncodeError::Unencodable {
                tag: 65,
                kind: other.kind(),
            })
        }
    }
    crate::tags::encode_scaled(set, &mut items)?;
    // Unrecognized tags, original order.
    for (tag, value) in &set.unknown {
        push_item(*tag, value, &mut items);
    }

    // Outer length covers all items plus the 4-byte Tag 1 checksum item appended below.
    let start = out.len();
    let value_len = items.len() + 4;
    out.extend_from_slice(&UAS_LS_KEY);
    ber_encode_len(value_len, out);
    out.extend_from_slice(&items);

    // Tag 1 Checksum — tag + length now; value computed over everything written this call.
    out.push(1);
    out.push(2);
    let checksum = bcc(out.get(start..).unwrap_or(&[]));
    out.extend_from_slice(&checksum.to_be_bytes());
    Ok(())
}

/// Decode an ST 0601 local set: verify the UAS LS key, walk every TLV item into typed
/// fields (unknown tags preserved in order), then verify the Tag 1 checksum in the
/// final item over every byte before its value.
///
/// Fails only for a structural reason, and reports the first of these that applies:
/// framing ([`KlvDecodeError::BadKey`], [`KlvDecodeError::Truncated`],
/// [`KlvDecodeError::LengthOverflow`]); a final item that is not a 2-byte Tag 1
/// ([`KlvDecodeError::MissingChecksum`]); a checksum that mismatches
/// ([`KlvDecodeError::BadChecksum`]); a Tag 1 that occurs more than once, then a
/// Tag 2 that does ([`KlvDecodeError::RepeatedTag`]); the mandatory Tag 2 timestamp
/// absent or not 8 bytes ([`KlvDecodeError::BadTimestamp`]). So no item after a
/// Tag 1 is ever decoded into a returned set, and a returned set had exactly one
/// Tag 2. Where Tag 2 sits among the items is not checked.
///
/// A field's value never fails the set, and neither does a scaled tag or Tag 65
/// that occurs more than once: its field is `Invalid(Unparsable)` and every
/// occurrence is kept in [`St0601::unknown`].
pub fn decode(input: &[u8]) -> Result<St0601, KlvDecodeError> {
    let items = frame(input)?;
    let repeated = repeated_tags(items.clone());
    // The timestamp is settled after the checksum and the repeats, which outrank a
    // missing or malformed Tag 2. The 0 is a placeholder the loop never reads; the set
    // takes the decoded timestamp or is not returned.
    let mut timestamp: Result<u64, KlvDecodeError> = Err(KlvDecodeError::BadTimestamp);
    let mut set = St0601::new(0);
    let mut final_item: Option<Item<'_>> = None;
    for item in items {
        let item = item?;
        let Item { tag, value, .. } = item;
        match tag {
            // Settled after the walk: only the final item is the checksum.
            1 => {}
            2 => timestamp = read_u64(value).ok_or(KlvDecodeError::BadTimestamp),
            65 => match read_u8(value) {
                Some(v) if !repeated.contains(65) => set.version = FieldState::Value(v),
                _ => {
                    set.unknown.push((65, value.to_vec()));
                    set.version = FieldState::Invalid(Invalid::Unparsable);
                }
            },
            other => {
                if !crate::tags::decode_scaled(other, value, repeated.contains(other), &mut set) {
                    set.unknown.push((other, value.to_vec()));
                }
            }
        }
        final_item = Some(item);
    }

    // Tag 1 is mandatory and the final item; verify it over everything up to its
    // value bytes.
    let (embedded, value_start) = final_item
        .filter(|item| item.tag == 1)
        .and_then(|item| Some((read_u16(item.value)?, item.value_start)))
        .ok_or(KlvDecodeError::MissingChecksum)?;
    let computed = bcc(input.get(..value_start).unwrap_or(&[]));
    if computed != embedded {
        return Err(KlvDecodeError::BadChecksum { computed, embedded });
    }
    // The repeats come after the checksum: a flipped bit can turn any tag byte
    // into 1 or 2, and corruption is not reported as a repeat.
    if let Some(tag) = [1, 2].into_iter().find(|tag| repeated.contains(*tag)) {
        return Err(KlvDecodeError::RepeatedTag { tag });
    }
    set.timestamp_us = timestamp?;
    Ok(set)
}

/// Cheap Tag 2 peek: skip the key + outer length, scan items for Tag 2, return its
/// microsecond value. Returns `Ok(None)` when absent and
/// [`KlvDecodeError::BadTimestamp`] when present but not 8 bytes. Does NOT verify
/// the checksum.
///
/// It returns the first Tag 2 it meets and validates nothing after it, so it
/// answers for a set with a second Tag 2 that [`decode`] refuses with
/// [`KlvDecodeError::RepeatedTag`]. A set `decode` accepts has exactly one Tag 2.
pub fn precision_timestamp_us(input: &[u8]) -> Result<Option<u64>, KlvDecodeError> {
    for item in frame(input)? {
        let item = item?;
        if item.tag == 2 {
            return Ok(Some(
                read_u64(item.value).ok_or(KlvDecodeError::BadTimestamp)?,
            ));
        }
    }
    Ok(None)
}

/// Encode a set into freshly allocated `bytes::Bytes` for callers that hand ownership
/// downstream. Available under the `bytes` feature.
#[cfg(feature = "bytes")]
pub fn encode_to_bytes(set: &St0601) -> Result<bytes::Bytes, KlvEncodeError> {
    let mut out = Vec::new();
    encode(set, &mut out)?;
    Ok(bytes::Bytes::from(out))
}

/// Verify the UAS LS key and the outer BER length; return the items they frame.
fn frame(input: &[u8]) -> Result<Items<'_>, KlvDecodeError> {
    if read_bytes(input, 0, 16)? != UAS_LS_KEY.as_slice() {
        return Err(KlvDecodeError::BadKey);
    }
    let (value_len, offset) = ber_decode_len(input, 16)?;
    let end = offset
        .checked_add(value_len)
        .ok_or(KlvDecodeError::LengthOverflow)?;
    if end > input.len() {
        return Err(KlvDecodeError::Truncated {
            offset,
            needed: value_len,
            available: input.len().saturating_sub(offset),
        });
    }
    Ok(Items { input, offset, end })
}

/// The tags that occur more than once among `items`. The walk stops at an item the
/// input cannot back; `decode` reports that item's error when it reaches it.
fn repeated_tags(items: Items<'_>) -> TagSet {
    let mut seen = TagSet::default();
    let mut repeated = TagSet::default();
    for item in items.map_while(Result::ok) {
        if !seen.insert(item.tag) {
            repeated.insert(item.tag);
        }
    }
    repeated
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod encode_tests {
    use super::*;
    use alloc::{vec, vec::Vec};

    use marlin_field::{Kind, RawCode};

    #[test]
    fn uas_ls_key_first_and_last_bytes() {
        assert_eq!(UAS_LS_KEY[0], 0x06);
        assert_eq!(UAS_LS_KEY[15], 0x00);
    }

    #[test]
    fn timestamp_and_version_encode_byte_exact() {
        let mut set = St0601::new(0x0001_0203_0405_0607);
        set.version = FieldState::Value(0x0B);
        let mut out = Vec::new();
        encode(&set, &mut out).expect("encode");
        assert_eq!(
            out,
            vec![
                0x06, 0x0E, 0x2B, 0x34, 0x02, 0x0B, 0x01, 0x01, 0x0E, 0x01, 0x03, 0x01, 0x01, 0x00,
                0x00, 0x00, // UAS LS key (16)
                0x11, // outer BER length = 17
                0x02, 0x08, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, // Tag 2 timestamp
                0x41, 0x01, 0x0B, // Tag 65 version
                0x01, 0x02, 0x71, 0xAC, // Tag 1 checksum
            ]
        );
    }

    #[test]
    fn encode_starts_with_uas_ls_key() {
        let mut out = Vec::new();
        encode(&St0601::new(0), &mut out).expect("encode");
        assert_eq!(&out[..16], &UAS_LS_KEY);
    }

    #[test]
    fn checksum_item_is_last_four_bytes() {
        let mut set = St0601::new(0x0001_0203_0405_0607);
        set.version = FieldState::Value(0x0B);
        let mut out = Vec::new();
        encode(&set, &mut out).expect("encode");
        let tail = &out[out.len() - 4..];
        assert_eq!(
            tail,
            &[0x01, 0x02, 0x71, 0xAC],
            "tag 1, len 2, big-endian bcc"
        );
    }

    #[test]
    fn encode_appends_without_disturbing_existing_bytes() {
        let mut out = vec![0xDE, 0xAD];
        encode(&St0601::new(0), &mut out).expect("encode");
        assert_eq!(&out[..2], &[0xDE, 0xAD], "pre-existing bytes untouched");
        assert_eq!(&out[2..18], &UAS_LS_KEY, "key written after existing bytes");
    }

    #[test]
    fn failed_encode_leaves_out_untouched() {
        let mut set = St0601::new(1);
        set.platform_heading_deg = FieldState::Value(12.5);
        set.sensor_latitude_deg = FieldState::Value(90.0001);
        let mut out = vec![0xDE, 0xAD];
        let err = encode(&set, &mut out).expect_err("latitude is out of range");
        assert_eq!(err, KlvEncodeError::OutOfRange { tag: 13 });
        assert_eq!(out, vec![0xDE, 0xAD], "nothing written before the failure");
    }

    #[test]
    fn sender_error_on_version_is_unencodable() {
        let mut set = St0601::new(1);
        set.version = FieldState::SenderError(RawCode(0));
        let mut out = Vec::new();
        assert_eq!(
            encode(&set, &mut out),
            Err(KlvEncodeError::Unencodable {
                tag: 65,
                kind: Kind::SenderError(RawCode(0))
            })
        );
    }

    #[test]
    fn unparsable_version_emits_nothing_for_tag_65() {
        let mut set = St0601::new(1);
        set.version = FieldState::Invalid(Invalid::Unparsable);
        let mut out = Vec::new();
        encode(&set, &mut out).expect("encode");
        let mut bare = Vec::new();
        encode(&St0601::new(1), &mut bare).expect("encode");
        assert_eq!(out, bare);
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod decode_tests {
    use super::*;
    use alloc::{vec, vec::Vec};

    use crate::testing::KlvBuilder;

    #[test]
    fn round_trip_preserves_all_typed_fields() {
        let mut set = St0601::new(0x1122_3344_5566_7788);
        set.version = FieldState::Value(11);
        set.platform_heading_deg = FieldState::Value(360.0);
        set.platform_pitch_deg = FieldState::Value(-20.0);
        let mut buf = Vec::new();
        encode(&set, &mut buf).expect("encode");
        let decoded = decode(&buf).expect("decode");
        assert_eq!(decoded, set);
    }

    #[test]
    fn unknown_tags_survive_round_trip_in_order() {
        let mut set = St0601::new(7);
        set.unknown = vec![(0x70, vec![0xDE, 0xAD]), (0x71, vec![0x01])];
        let mut buf = Vec::new();
        encode(&set, &mut buf).expect("encode");
        let decoded = decode(&buf).expect("decode");
        assert_eq!(
            decoded.unknown,
            vec![(0x70, vec![0xDE, 0xAD]), (0x71, vec![0x01])],
            "unknown tags preserved in original order"
        );
        assert_eq!(decoded, set);
    }

    #[test]
    fn corrupted_checksum_is_rejected() {
        let packet = KlvBuilder::new()
            .timestamp(42)
            .version(1)
            .build_bad_checksum();
        let err = decode(&packet).expect_err("checksum no longer matches");
        assert!(
            matches!(err, KlvDecodeError::BadChecksum { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn absent_checksum_is_missing_checksum() {
        // A keyed set whose only item is Tag 2, with no Tag 1 at all.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(10);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn one_byte_checksum_is_missing_checksum() {
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(13);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x01, 0x01, 0x00]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn item_after_the_checksum_is_missing_checksum() {
        // Tag 2, a Tag 1 that verifies the bytes before it, then Tag 5: the
        // heading would be decoded with no checksum over it.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .after_checksum(5, &[0x71, 0xC2])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn tag_2_occurring_twice_is_repeated_tag() {
        let packet = KlvBuilder::new().timestamp(7).timestamp(8).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 2 }));
    }

    #[test]
    fn tag_1_before_the_final_checksum_is_repeated_tag() {
        // The final Tag 1 is correct over every byte before it, the earlier Tag 1
        // included.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .tag(1, &[0xAB, 0xCD])
            .version(11)
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 1 }));
    }

    #[test]
    fn wrong_length_tag_1_before_the_final_checksum_is_repeated_tag() {
        let packet = KlvBuilder::new().timestamp(7).tag(1, &[0xAB]).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 1 }));
    }

    #[test]
    fn two_tag_1_items_with_neither_final_is_missing_checksum() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .tag(1, &[0xAB, 0xCD])
            .after_checksum(5, &[0x71, 0xC2])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn wrong_length_final_tag_1_after_an_earlier_tag_1_is_missing_checksum() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .after_checksum(1, &[0xAB])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn tag_2_occurring_twice_with_one_of_the_wrong_length_is_repeated_tag() {
        // The count is checked before the length, in either order of the two.
        let short_last = KlvBuilder::new().timestamp(7).tag(2, &[0; 7]).build();
        assert_eq!(
            decode(&short_last),
            Err(KlvDecodeError::RepeatedTag { tag: 2 })
        );
        let short_first = KlvBuilder::new().tag(2, &[0; 7]).timestamp(7).build();
        assert_eq!(
            decode(&short_first),
            Err(KlvDecodeError::RepeatedTag { tag: 2 })
        );
    }

    #[test]
    fn tag_2_occurring_twice_with_the_same_bytes_is_repeated_tag() {
        let packet = KlvBuilder::new().timestamp(7).timestamp(7).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 2 }));
    }

    #[test]
    fn truncated_item_outranks_a_missing_checksum() {
        // Tag 2, then Tag 5 claiming 2 bytes with 1 present, and no Tag 1.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(13);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x02, 0x71]);
        assert!(matches!(
            decode(&packet),
            Err(KlvDecodeError::Truncated { .. })
        ));
    }

    #[test]
    fn mismatching_tag_1_that_is_not_final_is_missing_checksum() {
        // The Tag 1 in the middle does not match the bytes before it, and it is
        // not the checksum: the final item is.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .after_checksum(5, &[0x71, 0xC2])
            .build_bad_checksum();
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn checksum_mismatch_outranks_a_repeated_tag_1() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .tag(1, &[0xAB, 0xCD])
            .build_bad_checksum();
        assert!(matches!(
            decode(&packet),
            Err(KlvDecodeError::BadChecksum { .. })
        ));
    }

    #[test]
    fn checksum_mismatch_outranks_a_repeated_tag_2() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .timestamp(8)
            .build_bad_checksum();
        assert!(matches!(
            decode(&packet),
            Err(KlvDecodeError::BadChecksum { .. })
        ));
    }

    #[test]
    fn missing_checksum_outranks_a_repeated_tag() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .timestamp(8)
            .after_checksum(5, &[0x71, 0xC2])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::MissingChecksum));
    }

    #[test]
    fn repeated_tag_1_outranks_a_repeated_tag_2() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .timestamp(8)
            .tag(1, &[0xAB, 0xCD])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 1 }));
    }

    #[test]
    fn repeated_tag_1_outranks_a_bad_timestamp() {
        let packet = KlvBuilder::new().tag(1, &[0xAB, 0xCD]).version(9).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 1 }));
    }

    #[test]
    fn absent_timestamp_is_bad_timestamp() {
        let packet = KlvBuilder::new().version(9).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTimestamp));
    }

    #[test]
    fn seven_byte_timestamp_is_bad_timestamp() {
        let packet = KlvBuilder::new().tag(2, &[0; 7]).build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTimestamp));
    }

    #[test]
    fn checksum_mismatch_outranks_a_bad_timestamp() {
        let absent = KlvBuilder::new().version(9).build_bad_checksum();
        assert!(matches!(
            decode(&absent),
            Err(KlvDecodeError::BadChecksum { .. })
        ));
        let short = KlvBuilder::new().tag(2, &[0; 7]).build_bad_checksum();
        assert!(matches!(
            decode(&short),
            Err(KlvDecodeError::BadChecksum { .. })
        ));
    }

    #[test]
    fn wrong_key_is_bad_key() {
        let mut packet = KlvBuilder::new().timestamp(1).build();
        packet[0] = 0x00; // break the UL key
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadKey));
    }

    #[test]
    fn tag_65_wrong_length_is_unparsable_and_keeps_its_bytes() {
        // Tag 65 (UAS LS version) is a 1-byte tag; a wire length of 2 cannot be read
        // as the typed field, so the field is unparsable and the bytes are kept.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .tag(65, &[0x0B, 0x00])
            .build();

        let decoded = decode(&packet).expect("decode");
        assert_eq!(decoded.version, FieldState::Invalid(Invalid::Unparsable));
        assert_eq!(decoded.unknown, vec![(65, vec![0x0B, 0x00])]);

        // Re-encoding reproduces the packet byte for byte: Tag 2, then the kept bytes
        // in `unknown`, then Tag 1.
        let mut re_encoded = Vec::new();
        encode(&decoded, &mut re_encoded).expect("re-encode");
        assert_eq!(
            re_encoded, packet,
            "tag 65 kept bytes must re-encode verbatim"
        );
    }

    #[test]
    fn tag_65_occurring_twice_is_invalid_and_both_are_kept() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .version(11)
            .version(12)
            .build();

        let decoded = decode(&packet).expect("decode");
        assert_eq!(decoded.version, FieldState::Invalid(Invalid::Unparsable));
        assert_eq!(decoded.unknown, vec![(65, vec![11]), (65, vec![12])]);

        let mut re_encoded = Vec::new();
        encode(&decoded, &mut re_encoded).expect("re-encode");
        assert_eq!(re_encoded, packet, "both occurrences re-encode verbatim");
        assert_eq!(decode(&re_encoded).expect("re-decode"), decoded);
    }

    #[test]
    fn tag_65_readable_beside_a_wrong_length_occurrence_is_invalid() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .version(11)
            .tag(65, &[0x0B, 0x00])
            .build();

        let decoded = decode(&packet).expect("decode");
        assert_eq!(decoded.version, FieldState::Invalid(Invalid::Unparsable));
        assert_eq!(
            decoded.unknown,
            vec![(65, vec![11]), (65, vec![0x0B, 0x00])]
        );
    }

    #[test]
    fn malformed_inputs_error_without_panicking() {
        let wrong_key: [u8; 16] = [0xFF; 16];
        let cases: Vec<Vec<u8>> = vec![
            vec![],                 // empty
            vec![0x06, 0x0E, 0x2B], // partial key
            UAS_LS_KEY.to_vec(),    // key only, no outer length
            wrong_key.to_vec(),     // 16 bytes, wrong UL
            {
                let mut v = UAS_LS_KEY.to_vec();
                v.push(0x05); // outer len = 5 but no item bytes follow
                v
            },
            {
                let mut v = UAS_LS_KEY.to_vec();
                v.extend_from_slice(&[0x03, 0x02, 0x08, 0x00]); // Tag 2 claims 8 bytes, 1 present
                v
            },
            {
                let mut v = UAS_LS_KEY.to_vec();
                v.push(0x80); // indefinite outer length
                v
            },
            {
                let mut v = UAS_LS_KEY.to_vec();
                v.extend_from_slice(&[0x82, 0x01]); // long-form outer len missing a byte
                v
            },
        ];
        for case in &cases {
            assert!(
                decode(case).is_err(),
                "expected Err, got Ok for {case:02X?}"
            );
        }
    }

    #[test]
    fn item_claiming_more_bytes_than_the_input_is_truncated() {
        let mut v = UAS_LS_KEY.to_vec();
        v.extend_from_slice(&[0x03, 0x02, 0x08, 0x00]); // Tag 2 claims 8 bytes, 1 present
        assert!(matches!(decode(&v), Err(KlvDecodeError::Truncated { .. })));
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod precision_timestamp_us_tests {
    use super::*;

    use crate::testing::KlvBuilder;

    #[test]
    fn present_timestamp_is_returned_without_full_decode() {
        let packet = KlvBuilder::new()
            .timestamp(0x0102_0304_0506_0708)
            .version(1)
            .build_bad_checksum();
        assert_eq!(
            precision_timestamp_us(&packet),
            Ok(Some(0x0102_0304_0506_0708))
        );
    }

    #[test]
    fn absent_timestamp_returns_none() {
        // A valid-keyed local set whose only item is Tag 65 (no Tag 2).
        let packet = KlvBuilder::new().version(9).build();
        assert_eq!(precision_timestamp_us(&packet), Ok(None));
    }

    #[test]
    fn wrong_length_timestamp_is_bad_timestamp() {
        let packet = KlvBuilder::new().tag(2, &[0; 4]).build();
        assert_eq!(
            precision_timestamp_us(&packet),
            Err(KlvDecodeError::BadTimestamp)
        );
    }

    #[test]
    fn first_of_two_timestamps_is_returned_from_a_set_decode_refuses() {
        let packet = KlvBuilder::new()
            .timestamp(0x0102_0304_0506_0708)
            .timestamp(0x1112_1314_1516_1718)
            .build();
        assert_eq!(
            precision_timestamp_us(&packet),
            Ok(Some(0x0102_0304_0506_0708))
        );
        assert_eq!(decode(&packet), Err(KlvDecodeError::RepeatedTag { tag: 2 }));
    }

    #[test]
    fn nothing_after_the_first_timestamp_is_checked() {
        // The second Tag 2 has the wrong length; the peek never reaches it.
        let packet = KlvBuilder::new().timestamp(7).tag(2, &[0; 4]).build();
        assert_eq!(precision_timestamp_us(&packet), Ok(Some(7)));
    }

    #[test]
    fn truncated_input_errors_without_panicking() {
        assert!(precision_timestamp_us(&[0x06, 0x0E]).is_err());
        assert!(precision_timestamp_us(&UAS_LS_KEY).is_err());
    }
}

#[cfg(all(test, feature = "bytes"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod bytes_feature_tests {
    use super::*;

    #[test]
    fn encode_to_bytes_matches_encode_into_vec() {
        let mut set = St0601::new(5);
        set.version = FieldState::Value(1);
        let mut vec_out = Vec::new();
        encode(&set, &mut vec_out).expect("encode");
        let bytes_out = encode_to_bytes(&set).expect("encode_to_bytes");
        assert_eq!(bytes_out.as_ref(), vec_out.as_slice());
    }

    #[test]
    fn encode_to_bytes_reports_encode_errors() {
        let mut set = St0601::new(5);
        set.sensor_latitude_deg = FieldState::Value(f64::NAN);
        assert_eq!(
            encode_to_bytes(&set),
            Err(KlvEncodeError::OutOfRange { tag: 13 })
        );
    }
}
