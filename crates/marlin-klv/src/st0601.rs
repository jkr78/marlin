use alloc::vec::Vec;

use marlin_field::{FieldState, Invalid};

use crate::ber::{
    ber_decode_len, ber_encode_len, ber_oid_decode, push_item, read_bytes, read_u16, read_u64,
    read_u8,
};
use crate::checksum::bcc;
use crate::error::{KlvDecodeError, KlvEncodeError};

/// The 16-byte key of a MISB ST 0601 UAS Datalink Local Set packet.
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
/// [`St0601::unknown`]: the decoder does not pick one. Unrecognized tags,
/// those of 128 and above included, round-trip via [`St0601::unknown`], so
/// broadening the typed set is additive.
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
    /// Tag 15: sensor true altitude in meters MSL (−900..=19000; u16 on the wire).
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
    /// Tag 21: slant range in meters (0..=5 000 000; u32 on the wire).
    pub slant_range_m: FieldState<f64>,
    /// Tag 22: target width in meters (0..=10 000; u16 on the wire).
    pub target_width_m: FieldState<f64>,
    /// Tag 23: frame center latitude in degrees WGS84 (−90..=90; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub frame_center_latitude_deg: FieldState<f64>,
    /// Tag 24: frame center longitude in degrees WGS84 (−180..=180; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub frame_center_longitude_deg: FieldState<f64>,
    /// Tag 25: frame center elevation in meters MSL (−900..=19000; u16 on the wire).
    pub frame_center_elevation_m: FieldState<f64>,
    /// Tag 40: target location latitude in degrees WGS84 (−90..=90; i32 on the wire,
    /// `i32::MIN` is the sentinel).
    pub target_location_latitude_deg: FieldState<f64>,
    /// Tag 41: target location longitude in degrees WGS84 (−180..=180; i32 on the
    /// wire, `i32::MIN` is the sentinel).
    pub target_location_longitude_deg: FieldState<f64>,
    /// Tag 42: target location elevation in meters MSL (−900..=19000; u16 on the wire).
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
    /// A tag is a `u32`, and `encode` writes any of them in the fewest bytes.
    pub unknown: Vec<(u32, Vec<u8>)>,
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

/// One item of a packet: its tag, its value bytes, and the offset of those
/// bytes in the input.
#[derive(Clone, Copy)]
struct Item<'a> {
    tag: u32,
    value: &'a [u8],
    value_start: usize,
}

/// The items of a packet, in wire order. An item that cannot be read, for a tag
/// that is no number or for running past the end of the packet, is yielded as
/// its error, and the walk ends there.
#[derive(Clone)]
struct Items<'a> {
    /// The whole packet: [`frame`] takes an input that ends where the outer
    /// length declares, so the end of this slice bounds every item.
    packet: &'a [u8],
    offset: usize,
}

impl<'a> Iterator for Items<'a> {
    type Item = Result<Item<'a>, KlvDecodeError>;

    fn next(&mut self) -> Option<Self::Item> {
        let offset = self.offset;
        if offset >= self.packet.len() {
            return None;
        }
        let item = read_item(self.packet, offset);
        self.offset = match &item {
            Ok(item) => item.value_start + item.value.len(),
            Err(_) => self.packet.len(),
        };
        Some(item)
    }
}

/// A set of the tag numbers below 256, one bit per tag. It finds the repeats,
/// which matter for a tag the decoder reads into a field and for Tag 1, and each
/// of those is below 256.
#[derive(Default)]
struct TagSet([u64; 4]);

impl TagSet {
    /// Add `tag`; `true` when it was not in the set. A tag of 256 or above is
    /// never in the set.
    fn insert(&mut self, tag: u32) -> bool {
        let (word, bit) = Self::word_and_bit(tag);
        let Some(word) = self.0.get_mut(word) else {
            return true;
        };
        let added = *word & bit == 0;
        *word |= bit;
        added
    }

    fn contains(&self, tag: u32) -> bool {
        let (word, bit) = Self::word_and_bit(tag);
        self.0.get(word).is_some_and(|word| word & bit != 0)
    }

    /// The index of the word that would hold `tag`, which is past the last word
    /// for a tag of 256 or above, and the tag's bit in that word.
    fn word_and_bit(tag: u32) -> (usize, u64) {
        (
            usize::try_from(tag >> 6).unwrap_or(usize::MAX),
            1 << (tag & 63),
        )
    }
}

/// Encode a `St0601` set into `out` (appended) in framing order: UAS LS key, outer BER
/// length, Tag 2 (mandatory timestamp), Tag 65, the scaled tags ascending, the
/// preserved unknown tags, and the Tag 1 checksum last. `out` may be non-empty; the
/// checksum covers only this call's bytes. Two calls on one `out` leave two packets
/// back to back, and [`decode`] takes one packet: hand it each call's bytes.
///
/// A value emits its range-checked count, a sender error the tag's own error
/// indicator; a not-available or unparsable field emits nothing (the bytes of an
/// unparsable field ride in `unknown`).
///
/// # Errors
///
/// Any other state, or a value outside the tag's range or NaN, is a
/// [`KlvEncodeError`], and `out` is untouched on `Err`.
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

/// Decode one ST 0601 packet: verify the UAS LS key and that the input ends where
/// the outer length declares, walk every TLV item into typed fields (unknown tags
/// preserved in order), then verify the Tag 1 checksum in the final item over every
/// byte before its value.
///
/// `input` is exactly one packet. Bytes after the end the outer length declares, a
/// second packet included, are [`KlvDecodeError::TrailingBytes`], whose `offset` is
/// where the packet ends. [`packets`](crate::packets) splits a buffer that holds
/// several.
///
/// A field's value never fails the set, and neither does a scaled tag or Tag 65
/// that occurs more than once: its field is `Invalid(Unparsable)` and every
/// occurrence is kept in [`St0601::unknown`].
///
/// # Errors
///
/// Fails only for a fault, a structural defect of the input. This list is the fault
/// order: an input that holds several faults reports the first of them.
///
/// 1. Framing: [`Truncated`](KlvDecodeError::Truncated), the input is shorter than
///    the 16-byte key.
/// 2. Framing: [`BadKey`](KlvDecodeError::BadKey), the key is not [`UAS_LS_KEY`].
/// 3. Framing: `Truncated`, the input ends before the octets of the outer length or
///    before the end it declares; [`LengthOverflow`](KlvDecodeError::LengthOverflow),
///    the outer length is the indefinite form, has more octets than a `usize`, or
///    declares an end past `usize::MAX`.
/// 4. Framing: [`TrailingBytes`](KlvDecodeError::TrailingBytes), the input holds
///    bytes after the end the outer length declares.
/// 5. Framing, for the first item that has one: [`BadTag`](KlvDecodeError::BadTag),
///    its tag has a leading `0x80` byte or is above `u32::MAX`;
///    [`ItemOverrun`](KlvDecodeError::ItemOverrun), its tag, its length octets or
///    its value run past that end; `LengthOverflow`, its own length is one of the
///    three in step 3.
/// 6. Checksum: [`MissingChecksum`](KlvDecodeError::MissingChecksum), the packet has
///    no item, or its final item is not a 2-byte Tag 1.
/// 7. Checksum: [`BadChecksum`](KlvDecodeError::BadChecksum), the Tag 1 value does
///    not match the checksum computed over every byte before it.
/// 8. Repeat: [`RepeatedTag`](KlvDecodeError::RepeatedTag) for Tag 1, which occurs
///    more than once.
/// 9. Repeat: `RepeatedTag` for Tag 2, which occurs more than once.
/// 10. Timestamp: [`BadTimestamp`](KlvDecodeError::BadTimestamp), the mandatory
///     Tag 2 is absent or not 8 bytes.
///
/// The two variants of step 3 are not ranked against each other, and neither are
/// the three of step 5: a length is read from its first octet on, and so is an
/// item, tag then length then value, and the first thing wrong with it decides.
///
/// Framing is reported in the order it is read, and the checksum cannot come before
/// it, because the final item is found through the outer length (ADR-0017). The
/// mismatch comes before the repeats because one flipped bit can turn a tag into 1
/// or 2, and corruption is not reported as a repeat (ADR-0016).
///
/// So no item after a Tag 1 is ever decoded into a returned set, and a returned set
/// had exactly one Tag 2. Where Tag 2 sits among the items is not checked.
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
    // The repeats come after the checksum: a flipped bit can turn a tag into 1
    // or 2, and corruption is not reported as a repeat.
    if let Some(tag) = [1, 2].into_iter().find(|tag| repeated.contains(*tag)) {
        return Err(KlvDecodeError::RepeatedTag { tag });
    }
    set.timestamp_us = timestamp?;
    Ok(set)
}

/// Cheap Tag 2 peek: skip the key + outer length, scan items for Tag 2, return its
/// microsecond value. Returns `Ok(None)` when absent. Does NOT verify the checksum.
///
/// `input` is exactly one packet, as for [`decode`].
///
/// It returns the first Tag 2 it meets and validates nothing after it, so it
/// answers for a set with a second Tag 2 that [`decode`] refuses with
/// [`KlvDecodeError::RepeatedTag`]. A set `decode` accepts has exactly one Tag 2.
///
/// # Errors
///
/// Fails for the framing faults of [`decode`](decode#errors), in the fault order
/// given there, with the items read only as far as the first Tag 2; then
/// [`KlvDecodeError::BadTimestamp`] when that Tag 2 is not 8 bytes. It checks no
/// checksum and no repeat.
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
///
/// # Errors
///
/// Fails as [`encode`] does.
#[cfg(feature = "bytes")]
pub fn encode_to_bytes(set: &St0601) -> Result<bytes::Bytes, KlvEncodeError> {
    let mut out = Vec::new();
    encode(set, &mut out)?;
    Ok(bytes::Bytes::from(out))
}

/// Read the item that starts at `offset` in `packet`, which ends at the end the
/// outer length declares.
fn read_item(packet: &[u8], offset: usize) -> Result<Item<'_>, KlvDecodeError> {
    let (tag, length_start) =
        ber_oid_decode(packet, offset).map_err(|err| overrun(err, None, offset))?;
    let (len, value_start) =
        ber_decode_len(packet, length_start).map_err(|err| overrun(err, Some(tag), offset))?;
    let value =
        read_bytes(packet, value_start, len).map_err(|err| overrun(err, Some(tag), offset))?;
    Ok(Item {
        tag,
        value,
        value_start,
    })
}

/// The readers report a read past the end of their slice as `Truncated`. For an
/// item the slice ends at the packet's declared end, so that is an overrun of the
/// item that starts at `offset`; `tag` is `None` when the end falls inside the tag.
fn overrun(err: KlvDecodeError, tag: Option<u32>, offset: usize) -> KlvDecodeError {
    match err {
        KlvDecodeError::Truncated { .. } => KlvDecodeError::ItemOverrun { tag, offset },
        other => other,
    }
}

/// Verify the UAS LS key and the outer length, and that the input ends where the
/// outer length declares; return the items of the packet.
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
    if end < input.len() {
        return Err(KlvDecodeError::TrailingBytes {
            offset: end,
            count: input.len() - end,
        });
    }
    Ok(Items {
        packet: input,
        offset,
    })
}

/// The tags that occur more than once among `items`. The walk stops at an item that
/// cannot be read; `decode` reports that item's error when it reaches it.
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

    #[test]
    fn unknown_tag_of_128_or_above_is_written_in_the_fewest_bytes() {
        let mut set = St0601::new(7);
        set.unknown = vec![
            (130, vec![0xAA]),
            (23_298, vec![0xBB]),
            (u32::MAX, vec![0xCC]),
        ];
        let mut out = Vec::new();
        encode(&set, &mut out).expect("encode");
        // The key, the outer length and the 10 bytes of Tag 2 come first.
        assert_eq!(
            out[27..out.len() - 4],
            [
                0x81, 0x02, 0x01, 0xAA, // Tag 130
                0x81, 0xB6, 0x02, 0x01, 0xBB, // Tag 23298
                0x8F, 0xFF, 0xFF, 0xFF, 0x7F, 0x01, 0xCC, // Tag u32::MAX
            ]
        );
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
    fn tags_of_128_and_above_are_kept_in_unknown_under_their_numbers() {
        // The items are the examples of ST 0601.19, written out as the standard
        // has them: Item 128 (Wavelengths List), Item 129 (Target ID), Item 130
        // (Airbase Locations), Item 136 (Leap Seconds) and Item 143 (Metadata
        // Substream ID Pack).
        let wavelengths: [u8; 14] = [
            0x0D, 0x15, 0x00, 0x00, 0x07, 0xD0, 0x00, 0x00, 0x0F, 0xA0, 0x4E, 0x4E, 0x49, 0x52,
        ];
        let airbases: [u8; 24] = [
            0x0B, 0x40, 0x6B, 0xC2, 0x09, 0x19, 0xBD, 0xA5, 0x54, 0x07, 0x0E, 0x00, 0x0B, 0x40,
            0x78, 0x3C, 0xB8, 0x19, 0xA2, 0x92, 0x74, 0x07, 0xC6, 0x00,
        ];
        let substream: [u8; 17] = [
            0x00, 0x8D, 0xC4, 0xF4, 0x62, 0x3E, 0xA2, 0x5A, 0x85, 0x9C, 0x5D, 0x0A, 0xF0, 0xC9,
            0x5E, 0x8C, 0x39,
        ];
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x81, 0x00, 0x0E])
            .raw(&wavelengths)
            .raw(&[0x81, 0x01, 0x04, 0x41, 0x31, 0x32, 0x33])
            .raw(&[0x81, 0x02, 0x18])
            .raw(&airbases)
            .raw(&[0x81, 0x08, 0x01, 0x1E])
            .raw(&[0x81, 0x0F, 0x11])
            .raw(&substream)
            .build();
        let decoded = decode(&packet).expect("decode");
        assert_eq!(
            decoded.unknown,
            vec![
                (128, wavelengths.to_vec()),
                (129, b"A123".to_vec()),
                (130, airbases.to_vec()),
                (136, vec![0x1E]),
                (143, substream.to_vec()),
            ]
        );
        let mut encoded = Vec::new();
        encode(&decoded, &mut encoded).expect("encode");
        assert_eq!(encoded, packet, "the packet is in framing order");
    }

    #[test]
    fn second_byte_of_a_tag_is_not_counted_as_tag_1_or_tag_2() {
        // Tag 129 is 81 01 and Tag 130 is 81 02.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x81, 0x01, 0x01, 0xAA])
            .raw(&[0x81, 0x02, 0x01, 0xBB])
            .build();
        let decoded = decode(&packet).expect("decode");
        assert_eq!(decoded.timestamp_us, 7);
        assert_eq!(decoded.unknown, vec![(129, vec![0xAA]), (130, vec![0xBB])]);
    }

    #[test]
    fn largest_tag_round_trips() {
        let mut set = St0601::new(7);
        set.unknown = vec![(16_383, vec![1]), (16_384, vec![2]), (u32::MAX, vec![3])];
        let mut buf = Vec::new();
        encode(&set, &mut buf).expect("encode");
        assert_eq!(decode(&buf), Ok(set));
    }

    #[test]
    fn unknown_tag_occurring_twice_is_kept_twice() {
        // Below 256, where the repeats are counted, and above it.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .tag(130, &[1])
            .tag(130, &[2])
            .tag(300, &[3])
            .tag(300, &[4])
            .build();
        let decoded = decode(&packet).expect("decode");
        assert_eq!(
            decoded.unknown,
            vec![
                (130, vec![1]),
                (130, vec![2]),
                (300, vec![3]),
                (300, vec![4])
            ]
        );
    }

    #[test]
    fn padded_tag_is_bad_tag() {
        // 80 05 spells Tag 5 with a leading group of zeros.
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x80, 0x05, 0x02, 0x71, 0xC2])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 27 }));
    }

    #[test]
    fn padded_tag_2_is_bad_tag_and_no_timestamp() {
        let packet = KlvBuilder::new()
            .raw(&[0x80, 0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 17 }));
    }

    #[test]
    fn tag_above_u32_max_is_bad_tag() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x90, 0x80, 0x80, 0x80, 0x00, 0x01, 0xAA])
            .build();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 27 }));
    }

    #[test]
    fn tag_above_u32_max_cut_off_by_the_declared_end_is_bad_tag() {
        // Tag 2, then four bytes that already put a tag above u32::MAX.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(14);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x90, 0x80, 0x80, 0x80]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 27 }));
    }

    #[test]
    fn bad_tag_outranks_a_checksum_mismatch() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x80, 0x05, 0x02, 0x71, 0xC2])
            .build_bad_checksum();
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 27 }));
    }

    #[test]
    fn bad_tag_outranks_an_item_overrun_after_it() {
        // A padded tag, then Tag 5 claiming 2 bytes with 1 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(6);
        packet.extend_from_slice(&[0x80, 0x05, 0x00]);
        packet.extend_from_slice(&[0x05, 0x02, 0x71]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadTag { offset: 17 }));
    }

    #[test]
    fn tag_cut_off_by_the_declared_end_is_item_overrun_with_no_tag() {
        // Tag 2, then 81, the first byte of a tag, as the last byte of the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(11);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.push(0x81);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: None,
                offset: 27
            })
        );
    }

    #[test]
    fn tag_of_128_or_above_with_its_value_past_the_declared_end_is_item_overrun() {
        // Tag 2, then Tag 130 claiming 2 bytes with 1 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(14);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x81, 0x02, 0x02, 0xAA]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(130),
                offset: 27
            })
        );
    }

    #[test]
    fn repeat_set_does_not_track_a_tag_of_256_or_above() {
        let mut seen = TagSet::default();
        assert!(seen.insert(255));
        assert!(!seen.insert(255));
        assert!(seen.contains(255));
        assert!(seen.insert(256));
        assert!(seen.insert(256), "never in the set");
        assert!(!seen.contains(256));
        // 320 is 64 when it is cut to a byte, and has the bit of Tag 0 in its word.
        assert!(seen.insert(320));
        assert!(!seen.contains(64));
        assert!(!seen.contains(0));
        assert!(!seen.contains(u32::MAX));
    }

    #[test]
    fn every_tag_whose_repeat_matters_is_one_the_repeat_set_tracks() {
        assert!(crate::tags().iter().all(|tag| tag.number < 256));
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
    fn item_overrun_outranks_a_missing_checksum() {
        // Tag 2, then Tag 5 claiming 2 bytes with 1 inside the packet, and no Tag 1.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(13);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x02, 0x71]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(5),
                offset: 27
            })
        );
    }

    #[test]
    fn item_overrun_outranks_a_repeated_tag() {
        // Two Tag 2 items, then Tag 5 claiming 2 bytes with 1 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(23);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 8]);
        packet.extend_from_slice(&[0x05, 0x02, 0x71]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(5),
                offset: 37
            })
        );
    }

    #[test]
    fn item_with_its_length_octet_past_the_declared_end_is_item_overrun() {
        // Tag 2, then a Tag 5 byte that is the last byte of the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(11);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.push(0x05);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(5),
                offset: 27
            })
        );
    }

    #[test]
    fn item_with_long_form_length_octets_past_the_declared_end_is_item_overrun() {
        // Tag 5 with a long-form length of 2 octets, 1 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(13);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x82, 0x01]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(5),
                offset: 27
            })
        );
    }

    #[test]
    fn final_tag_1_with_its_value_past_the_declared_end_is_item_overrun() {
        // A packet that decodes, with the length of its Tag 1 raised from 2 to 3.
        let mut packet = KlvBuilder::new().timestamp(7).build();
        let tag_1 = packet.len() - 4;
        assert_eq!(packet[tag_1..tag_1 + 2], [0x01, 0x02]);
        packet[tag_1 + 1] = 0x03;
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(1),
                offset: tag_1
            })
        );
    }

    #[test]
    fn item_with_an_indefinite_length_is_length_overflow() {
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(12);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x80]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::LengthOverflow));
    }

    #[test]
    fn item_with_a_length_wider_than_usize_is_length_overflow() {
        // Nine length octets are announced; the check comes before they are read.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(12);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x89]);
        assert_eq!(decode(&packet), Err(KlvDecodeError::LengthOverflow));
    }

    #[test]
    fn bytes_after_the_declared_end_are_trailing_bytes() {
        let mut packet = KlvBuilder::new().timestamp(7).build();
        let declared_end = packet.len();
        packet.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: declared_end,
                count: 3
            })
        );
    }

    #[test]
    fn second_packet_in_the_input_is_trailing_bytes() {
        // `encode` appends, so two calls put two packets back to back.
        let mut input = Vec::new();
        encode(&St0601::new(7), &mut input).expect("encode the first");
        let first_len = input.len();
        encode(&St0601::new(8), &mut input).expect("encode the second");
        assert_eq!(
            decode(&input),
            Err(KlvDecodeError::TrailingBytes {
                offset: first_len,
                count: input.len() - first_len
            })
        );
        assert_eq!(decode(&input[..first_len]), Ok(St0601::new(7)));
        assert_eq!(decode(&input[first_len..]), Ok(St0601::new(8)));
    }

    #[test]
    fn outer_length_that_stops_inside_the_final_tag_1_is_trailing_bytes() {
        // The outer length says 11: Tag 2 and the first byte of Tag 1. The Tag 1
        // value ends 3 bytes later and matches the bytes before it. Through 0.3.0
        // this decoded.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(11);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x01, 0x02]);
        let checksum = bcc(&packet);
        packet.extend_from_slice(&checksum.to_be_bytes());
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: 28,
                count: 3
            })
        );
    }

    #[test]
    fn trailing_bytes_outrank_a_missing_checksum() {
        // One Tag 2 item and no Tag 1, then a byte after the declared end.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(10);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.push(0xAA);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: 27,
                count: 1
            })
        );
    }

    #[test]
    fn trailing_bytes_outrank_a_checksum_mismatch() {
        let mut packet = KlvBuilder::new().timestamp(7).build_bad_checksum();
        let declared_end = packet.len();
        packet.push(0xAA);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: declared_end,
                count: 1
            })
        );
    }

    #[test]
    fn trailing_bytes_outrank_an_item_with_an_indefinite_length() {
        // Tag 2, then Tag 5 with the indefinite length, then a byte after the
        // declared end.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(12);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x80]);
        packet.push(0xAA);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: 29,
                count: 1
            })
        );
    }

    #[test]
    fn wrong_key_outranks_a_fault_in_the_outer_length() {
        let wrong_key = [0xFF; 16];
        // The outer length says 5 and no byte follows.
        let mut cut_short = wrong_key.to_vec();
        cut_short.push(0x05);
        assert_eq!(decode(&cut_short), Err(KlvDecodeError::BadKey));
        // The outer length is the indefinite form.
        let mut indefinite = wrong_key.to_vec();
        indefinite.push(0x80);
        assert_eq!(decode(&indefinite), Err(KlvDecodeError::BadKey));
    }

    #[test]
    fn wrong_key_outranks_trailing_bytes() {
        let mut packet = KlvBuilder::new().timestamp(7).build();
        packet[0] = 0x00;
        packet.push(0xAA);
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadKey));
    }

    #[test]
    fn input_shorter_than_the_outer_length_is_truncated() {
        // The outer length says 5 and 2 bytes follow.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.extend_from_slice(&[0x05, 0x41, 0x01]);
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::Truncated {
                offset: 17,
                needed: 5,
                available: 2
            })
        );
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
        packet[0] = 0x00; // break the key
        assert_eq!(decode(&packet), Err(KlvDecodeError::BadKey));
    }

    #[test]
    fn tag_65_wrong_length_is_unparsable_and_keeps_its_bytes() {
        // Tag 65 (UAS LS version) has a 1-byte value; a wire length of 2 cannot be read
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
            wrong_key.to_vec(),     // 16 bytes, wrong key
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
    fn item_claiming_more_bytes_than_the_packet_holds_is_item_overrun() {
        let mut v = UAS_LS_KEY.to_vec();
        v.extend_from_slice(&[0x03, 0x02, 0x08, 0x00]); // Tag 2 claims 8 bytes, 1 present
        assert_eq!(
            decode(&v),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(2),
                offset: 17
            })
        );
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
    fn timestamp_after_a_tag_of_128_or_above_is_returned() {
        // Tag 136 as ST 0601.19 writes it, then Tag 2.
        let packet = KlvBuilder::new()
            .raw(&[0x81, 0x08, 0x01, 0x1E])
            .timestamp(7)
            .build();
        assert_eq!(precision_timestamp_us(&packet), Ok(Some(7)));
    }

    #[test]
    fn padded_tag_before_the_first_timestamp_is_bad_tag() {
        let packet = KlvBuilder::new()
            .raw(&[0x80, 0x05, 0x00])
            .timestamp(7)
            .build();
        assert_eq!(
            precision_timestamp_us(&packet),
            Err(KlvDecodeError::BadTag { offset: 17 })
        );
    }

    #[test]
    fn padded_tag_after_the_first_timestamp_is_not_reached() {
        let packet = KlvBuilder::new()
            .timestamp(7)
            .raw(&[0x80, 0x05, 0x00])
            .build();
        assert_eq!(precision_timestamp_us(&packet), Ok(Some(7)));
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

    #[test]
    fn bytes_after_the_declared_end_are_trailing_bytes() {
        let mut packet = KlvBuilder::new().timestamp(7).build();
        let declared_end = packet.len();
        packet.extend_from_slice(&[0xAA, 0xBB]);
        assert_eq!(
            precision_timestamp_us(&packet),
            Err(KlvDecodeError::TrailingBytes {
                offset: declared_end,
                count: 2
            })
        );
    }

    #[test]
    fn timestamp_with_its_value_past_the_declared_end_is_item_overrun() {
        // Tag 65, then a Tag 2 claiming 8 bytes with 3 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(8);
        packet.extend_from_slice(&[0x41, 0x01, 0x0B]);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0]);
        assert_eq!(
            precision_timestamp_us(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(2),
                offset: 20
            })
        );
    }

    #[test]
    fn item_overrun_after_the_first_timestamp_is_not_reached() {
        // Tag 2, then Tag 5 claiming 2 bytes with 1 inside the packet.
        let mut packet = UAS_LS_KEY.to_vec();
        packet.push(13);
        packet.extend_from_slice(&[0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7]);
        packet.extend_from_slice(&[0x05, 0x02, 0x71]);
        assert_eq!(precision_timestamp_us(&packet), Ok(Some(7)));
        assert_eq!(
            decode(&packet),
            Err(KlvDecodeError::ItemOverrun {
                tag: Some(5),
                offset: 27
            })
        );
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
