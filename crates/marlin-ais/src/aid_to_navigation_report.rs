//! Aid-to-navigation report — AIS message Type 21.
//!
//! 272–360-bit payload (ITU-R M.1371-6 §A7-3.19, Tables 71 and
//! 72). The crate's first variable-length decoder: a fixed 272-bit part
//! carries a 20-character name, and an optional extension of up to 14
//! more characters follows, padded with spare bits to a byte boundary.
//! The extension length is derived from the payload length (gpsd's
//! rule): `(total_bits − 272) / 6` characters, capped at 14, remainder
//! bits ignored. Payloads longer than 360 bits are tolerated (the
//! crate's `<` floor policy); shorter than 272 are rejected.
//!
//! Edition 6 gives the extension a second use. It continues the name,
//! or, when it starts with `@@@`, it is a label to show in place of
//! the name: [`AidToNavigationReport::label`].

use alloc::string::String;

use marlin_field::FieldState;

use crate::shared_types::{
    check_message_type, read_dimensions, read_epfd, timestamp, trim_ais_string, LATITUDE, LONGITUDE,
};
use crate::{AisError, BitReader, Dimensions, EpfdType, Timestamp};

/// Minimum valid payload size for Type 21: the fixed part without a
/// name extension (ITU-R M.1371-6 §A7-3.19, Table 71).
pub const AID_TO_NAVIGATION_REPORT_BITS: usize = 272;

/// Characters in the fixed-part name field (120 bits).
const NAME_CHARS: usize = 20;

/// Maximum characters in the name extension (84 bits; Table 71).
const NAME_EXTENSION_MAX_CHARS: usize = 14;

/// What a name extension starts with when it is a label (Table 71).
const LABEL_PREFIX: &str = "@@@";

/// Type of aid to navigation (ITU-R M.1371-6 Table 72). All 32 codes
/// of the 5-bit field of Type 21 are named, so there is no `Reserved`
/// variant.
///
/// `#[non_exhaustive]` because Table 85 of the same edition continues
/// the table past code 31 for the 7-bit field of Type 28, which this
/// crate does not decode: a later version can name those codes here.
///
/// Codes 5–19 are the fixed AtoN (`is_fixed`), 20–31 the floating AtoN
/// (`is_floating`); 0–4 are neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AtonType {
    /// 0 — default, type of AtoN not specified.
    NotSpecified = 0,
    /// 1 — reference point.
    ReferencePoint = 1,
    /// 2 — RACON (radar transponder marking a navigation hazard) or
    /// MAtoN (mobile AtoN). Edition 5 gave it as RACON alone.
    #[doc(alias = "Racon")]
    RaconOrMaton = 2,
    /// 3 — fixed structure, such as oil platforms and wind farms.
    /// Edition 5 gave it as a fixed structure off-shore.
    #[doc(alias = "FixedStructureOffshore")]
    FixedStructure = 3,
    /// 4 — emergency wreck marking buoy.
    EmergencyWreckMarkingBuoy = 4,
    /// 5 — light, without sectors.
    LightWithoutSectors = 5,
    /// 6 — light, with sectors.
    LightWithSectors = 6,
    /// 7 — leading light front.
    LeadingLightFront = 7,
    /// 8 — leading light rear.
    LeadingLightRear = 8,
    /// 9 — beacon, cardinal N.
    BeaconCardinalNorth = 9,
    /// 10 — beacon, cardinal E.
    BeaconCardinalEast = 10,
    /// 11 — beacon, cardinal S.
    BeaconCardinalSouth = 11,
    /// 12 — beacon, cardinal W.
    BeaconCardinalWest = 12,
    /// 13 — beacon, port hand.
    BeaconPortHand = 13,
    /// 14 — beacon, starboard hand.
    BeaconStarboardHand = 14,
    /// 15 — beacon, preferred channel port hand.
    BeaconPreferredChannelPortHand = 15,
    /// 16 — beacon, preferred channel starboard hand.
    BeaconPreferredChannelStarboardHand = 16,
    /// 17 — beacon, isolated danger.
    BeaconIsolatedDanger = 17,
    /// 18 — beacon, safe water.
    BeaconSafeWater = 18,
    /// 19 — beacon, special mark.
    BeaconSpecialMark = 19,
    /// 20 — cardinal mark N.
    CardinalMarkNorth = 20,
    /// 21 — cardinal mark E.
    CardinalMarkEast = 21,
    /// 22 — cardinal mark S.
    CardinalMarkSouth = 22,
    /// 23 — cardinal mark W.
    CardinalMarkWest = 23,
    /// 24 — port hand mark.
    PortHandMark = 24,
    /// 25 — starboard hand mark.
    StarboardHandMark = 25,
    /// 26 — preferred channel port hand.
    PreferredChannelPortHand = 26,
    /// 27 — preferred channel starboard hand.
    PreferredChannelStarboardHand = 27,
    /// 28 — isolated danger.
    IsolatedDanger = 28,
    /// 29 — safe water.
    SafeWater = 29,
    /// 30 — special mark.
    SpecialMark = 30,
    /// 31 — light vessel / LANBY / rigs. Edition 6: only while moored
    /// and functioning as an AtoN.
    LightVessel = 31,
}

impl AtonType {
    /// Decode the 5-bit wire code. Only the low five bits of `v` are
    /// read, so every input maps to a named variant.
    pub(crate) fn from_u5(v: u8) -> Self {
        match v & 0x1F {
            1 => Self::ReferencePoint,
            2 => Self::RaconOrMaton,
            3 => Self::FixedStructure,
            4 => Self::EmergencyWreckMarkingBuoy,
            5 => Self::LightWithoutSectors,
            6 => Self::LightWithSectors,
            7 => Self::LeadingLightFront,
            8 => Self::LeadingLightRear,
            9 => Self::BeaconCardinalNorth,
            10 => Self::BeaconCardinalEast,
            11 => Self::BeaconCardinalSouth,
            12 => Self::BeaconCardinalWest,
            13 => Self::BeaconPortHand,
            14 => Self::BeaconStarboardHand,
            15 => Self::BeaconPreferredChannelPortHand,
            16 => Self::BeaconPreferredChannelStarboardHand,
            17 => Self::BeaconIsolatedDanger,
            18 => Self::BeaconSafeWater,
            19 => Self::BeaconSpecialMark,
            20 => Self::CardinalMarkNorth,
            21 => Self::CardinalMarkEast,
            22 => Self::CardinalMarkSouth,
            23 => Self::CardinalMarkWest,
            24 => Self::PortHandMark,
            25 => Self::StarboardHandMark,
            26 => Self::PreferredChannelPortHand,
            27 => Self::PreferredChannelStarboardHand,
            28 => Self::IsolatedDanger,
            29 => Self::SafeWater,
            30 => Self::SpecialMark,
            31 => Self::LightVessel,
            // Code 0; after the 5-bit mask nothing else reaches here.
            _ => Self::NotSpecified,
        }
    }

    /// The 5-bit wire code this variant was decoded from (Table 72). It
    /// is the discriminant of the variant, so a numeric cast gives it too.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Codes 5–19: Table 72's "fixed AtoN" group (lights and beacons).
    #[must_use]
    pub const fn is_fixed(self) -> bool {
        matches!(self.code(), 5..=19)
    }

    /// Codes 20–31: Table 72's "floating AtoN" group (marks and light
    /// vessels).
    #[must_use]
    pub const fn is_floating(self) -> bool {
        matches!(self.code(), 20..=31)
    }
}

/// Decoded aid-to-navigation report.
///
/// Every field the wire can leave without a value is a [`FieldState`]:
/// a not-available code is `NotAvailable`, an over-range dimension is
/// `AtLeast(bound)`, and a code the specification leaves undefined is
/// invalid with the raw code. The flags and the 8-bit status are plain
/// fields, exposed as the wire carries them.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)] // flags are the wire-format reality
pub struct AidToNavigationReport {
    /// Maritime Mobile Service Identity. AtoN use the `99MIDxxxx` form.
    pub mmsi: u32,
    /// Type of aid to navigation (Table 72).
    pub aton_type: AtonType,
    /// The 20-character name joined with the optional extension (up to
    /// 14 more characters), then trimmed of trailing `@` and spaces.
    /// Not available when the result is all padding. The `@` padding
    /// of a name shorter than 20 characters is dropped before the
    /// extension is appended, and nothing is put between the two. When
    /// the extension is a [`label`](Self::label), this is the
    /// 20-character name alone.
    pub name: FieldState<String>,
    /// The text to show in place of the name: a name extension that
    /// starts with `@@@`, without the `@@@` and trimmed as the name
    /// is. Not available when the extension is absent, is not a label
    /// or holds nothing after the `@@@`. Edition 6 adds the rule, so a
    /// station built to an earlier edition sends no label.
    pub label: FieldState<String>,
    /// Position accuracy flag: `true` for DGNSS-corrected fixes.
    pub position_accuracy: bool,
    /// Longitude in signed decimal degrees. Not available on `181°`;
    /// invalid with the raw code on any other code beyond ±180°.
    pub longitude_deg: FieldState<f64>,
    /// Latitude in signed decimal degrees. Not available on `91°`;
    /// invalid with the raw code on any other code beyond ±90°.
    pub latitude_deg: FieldState<f64>,
    /// Extent from the reported position, one field state per member.
    /// All not available for virtual AtoN and reference points (ITU:
    /// A = B = C = D = 0); 511 m / 63 m are the over-range bounds.
    pub dimensions: Dimensions,
    /// Electronic position-fixing device type. Not available on `0`;
    /// invalid with the raw code on the reserved codes `10` and `11`.
    pub epfd: FieldState<EpfdType>,
    /// Second of the UTC minute of the position fix, or a
    /// positioning-system status (codes 61..=63). Not available on `60`.
    pub timestamp: FieldState<Timestamp>,
    /// Off-position indicator: the position is outside the zone set
    /// at installation. A floating AtoN has drifted; for a fixed AtoN
    /// it is a suspected GNSS anomaly, a reading edition 6 adds. ITU:
    /// to be considered only when `timestamp` is a second.
    pub off_position: bool,
    /// Raw 8-bit AtoN status. ITU: "reserved for the indication of the
    /// AtoN status"; the layout is IEC 62288 Annex L, not ITU text.
    pub aton_status: u8,
    /// RAIM (Receiver Autonomous Integrity Monitoring) flag.
    pub raim: bool,
    /// Virtual AtoN flag: `true` when the aid does not physically exist.
    pub virtual_aton: bool,
    /// Assigned-mode flag (base station assigned this unit a schedule).
    pub assigned_flag: bool,
}

/// Decode a Type 21 aid-to-navigation report.
///
/// The name extension holds `min(14, (total_bits − 272) / 6)`
/// characters; any remaining bits are the byte-alignment spare and are
/// ignored. Payloads longer than the 360-bit Table 71 maximum are
/// tolerated and read as a 14-character extension. An extension that
/// starts with `@@@` is the label and is not joined to the name.
///
/// # Errors
///
/// - [`AisError::WrongMessageType`] if the payload is not a Type 21.
/// - [`AisError::PayloadTooShort`] if `total_bits < 272`.
pub fn decode_aid_to_navigation_report(
    bits: &[u8],
    total_bits: usize,
) -> Result<AidToNavigationReport, AisError> {
    check_message_type(bits, total_bits, &[21])?;
    if total_bits < AID_TO_NAVIGATION_REPORT_BITS {
        return Err(AisError::PayloadTooShort);
    }
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    let aton_type = AtonType::from_u5((r.u(5) & 0x1F) as u8);
    let mut name = r.string(NAME_CHARS);
    let position_accuracy = r.b();
    let longitude_deg = LONGITUDE.read_signed(r.i(28));
    let latitude_deg = LATITUDE.read_signed(r.i(27));
    let dimensions = read_dimensions(&mut r);
    let epfd = read_epfd(&mut r);
    let timestamp = timestamp(r.u(6));
    let off_position = r.b();
    let aton_status = (r.u(8) & 0xFF) as u8;
    let raim = r.b();
    let virtual_aton = r.b();
    let assigned_flag = r.b();
    r.skip(1); // spare

    // Cannot underflow: the floor check above guarantees total_bits >= 272.
    let extension_chars =
        ((total_bits - AID_TO_NAVIGATION_REPORT_BITS) / 6).min(NAME_EXTENSION_MAX_CHARS);
    let extension = r.string(extension_chars);
    let label_text = extension.strip_prefix(LABEL_PREFIX);
    if label_text.is_none() {
        // The name's own padding is not content; a trailing space is.
        name.truncate(name.trim_end_matches('@').len());
        name.push_str(&extension);
    }
    let name = trim_ais_string(name);
    let label = label_text.map_or(FieldState::NotAvailable, |text| {
        trim_ais_string(text.into())
    });

    Ok(AidToNavigationReport {
        mmsi,
        aton_type,
        name,
        label,
        position_accuracy,
        longitude_deg,
        latitude_deg,
        dimensions,
        epfd,
        timestamp,
        off_position,
        aton_status,
        raim,
        virtual_aton,
        assigned_flag,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use alloc::vec::Vec;

    use super::*;
    use crate::shared_types::sentinel;
    use crate::testing::{
        armor_encode, build_aivdm, dimensions_not_available, parse_raw, payload_of_type, text,
        undefined, write_ais_str, BitWriter,
    };
    use crate::{AisFragmentParser, AisMessageBody, PositioningStatus, Streaming};

    /// Every Table 71 field a test may want to vary. The spare bit is
    /// zero. `name` is the 20-character fixed field (`@`-padded when
    /// shorter); `extension` is written as exactly its own length in
    /// characters, followed by `tail_spare_bits` zero bits.
    #[allow(clippy::struct_excessive_bools)] // flags are the wire-format reality
    struct Fields {
        mmsi: u32,
        aton_type: u8,
        name: &'static [u8],
        extension: &'static [u8],
        tail_spare_bits: usize,
        pos_acc: bool,
        lon_raw: i64,
        lat_raw: i64,
        to_bow: u16,
        to_stern: u16,
        to_port: u8,
        to_starboard: u8,
        epfd: u8,
        timestamp: u8,
        off_position: bool,
        aton_status: u8,
        raim: bool,
        virtual_aton: bool,
        assigned: bool,
    }

    impl Default for Fields {
        fn default() -> Self {
            Self {
                mmsi: 992_000_001,
                aton_type: 0,
                name: b"",
                extension: b"",
                tail_spare_bits: 0,
                pos_acc: false,
                lon_raw: 0,
                lat_raw: 0,
                to_bow: 0,
                to_stern: 0,
                to_port: 0,
                to_starboard: 0,
                epfd: 0,
                timestamp: 0,
                off_position: false,
                aton_status: 0,
                raim: false,
                virtual_aton: false,
                assigned: false,
            }
        }
    }

    /// Pack `f` into a Type 21 payload (ITU-R M.1371-6 Table 71):
    /// 272 fixed bits, then the extension characters and tail spare.
    fn build_type21(f: &Fields) -> (Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 21); // msg_type
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(f.mmsi));
        w.u(5, u64::from(f.aton_type));
        write_ais_str(&mut w, f.name, NAME_CHARS);
        w.b(f.pos_acc);
        w.i(28, f.lon_raw);
        w.i(27, f.lat_raw);
        w.u(9, u64::from(f.to_bow));
        w.u(9, u64::from(f.to_stern));
        w.u(6, u64::from(f.to_port));
        w.u(6, u64::from(f.to_starboard));
        w.u(4, u64::from(f.epfd));
        w.u(6, u64::from(f.timestamp));
        w.b(f.off_position);
        w.u(8, u64::from(f.aton_status));
        w.b(f.raim);
        w.b(f.virtual_aton);
        w.b(f.assigned);
        w.b(false); // spare
        write_ais_str(&mut w, f.extension, f.extension.len());
        w.u(f.tail_spare_bits, 0);
        w.finish()
    }

    /// Spare bits that pad a `k`-character extension to a byte
    /// boundary: 272 is byte-aligned, so `(8 − 6k mod 8) mod 8`.
    fn alignment_spare(k: usize) -> usize {
        (8 - (6 * k) % 8) % 8
    }

    #[test]
    fn decodes_minimal_272_bits() {
        let (bits, total) = build_type21(&Fields {
            mmsi: 992_471_234,
            aton_type: 24, // port hand mark
            name: b"RED BUOY 7",
            pos_acc: true,
            lon_raw: 6_600_000,  // 11°E
            lat_raw: -2_880_000, // 4.8°S
            to_bow: 3,
            to_stern: 4,
            to_port: 1,
            to_starboard: 2,
            epfd: 1, // GPS
            timestamp: 42,
            off_position: true,
            aton_status: 0xA5,
            raim: true,
            virtual_aton: false,
            assigned: true,
            ..Fields::default()
        });
        assert_eq!(total, AID_TO_NAVIGATION_REPORT_BITS);
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 992_471_234);
        assert_eq!(msg.aton_type, AtonType::PortHandMark);
        assert_eq!(msg.name, text("RED BUOY 7"));
        assert!(msg.position_accuracy);
        assert!((msg.longitude_deg.value().unwrap() - 11.0).abs() < 1e-4);
        assert!((msg.latitude_deg.value().unwrap() + 4.8).abs() < 1e-4);
        assert_eq!(
            msg.dimensions,
            Dimensions {
                to_bow_m: FieldState::Value(3),
                to_stern_m: FieldState::Value(4),
                to_port_m: FieldState::Value(1),
                to_starboard_m: FieldState::Value(2),
            }
        );
        assert_eq!(msg.epfd, FieldState::Value(EpfdType::Gps));
        assert_eq!(msg.timestamp, FieldState::Value(Timestamp::Second(42)));
        assert!(msg.off_position);
        assert_eq!(msg.aton_status, 0xA5);
        assert!(msg.raim);
        assert!(!msg.virtual_aton);
        assert!(msg.assigned_flag);
    }

    #[test]
    fn extension_1_2_14_chars_with_alignment_spare() {
        // k = 1, 2 and 14 (the Table 71 maximum) with their 2 / 4 / 4
        // alignment spare bits give 280, 288 and 360-bit payloads.
        let cases: [(&[u8], usize); 3] = [(b"A", 280), (b"AB", 288), (b"ABCDEFGHIJKLMN", 360)];
        for (extension, expected_total) in cases {
            let (bits, total) = build_type21(&Fields {
                name: b"TWENTY CHARACTER NAM",
                extension,
                tail_spare_bits: alignment_spare(extension.len()),
                ..Fields::default()
            });
            assert_eq!(total, expected_total);
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            let mut expected = String::from("TWENTY CHARACTER NAM");
            expected.push_str(core::str::from_utf8(extension).unwrap());
            assert_eq!(msg.name, FieldState::Value(expected));
        }
    }

    #[test]
    fn extension_296_bits_three_vs_four_chars() {
        // Three characters plus 6 spare bits and four characters plus
        // none are both 296 bits; length alone cannot separate them,
        // so the decoder reads four and relies on `@` trimming.
        let (bits_3, total_3) = build_type21(&Fields {
            name: b"TWENTY CHARACTER NAM",
            extension: b"XYZ",
            tail_spare_bits: alignment_spare(3),
            ..Fields::default()
        });
        let (bits_4, total_4) = build_type21(&Fields {
            name: b"TWENTY CHARACTER NAM",
            extension: b"XYZ@",
            tail_spare_bits: alignment_spare(4),
            ..Fields::default()
        });
        assert_eq!(total_3, 296);
        assert_eq!(total_4, 296);
        let msg_3 = decode_aid_to_navigation_report(&bits_3, total_3).unwrap();
        let msg_4 = decode_aid_to_navigation_report(&bits_4, total_4).unwrap();
        assert_eq!(msg_3.name, text("TWENTY CHARACTER NAMXYZ"));
        assert_eq!(msg_3.name, msg_4.name);
    }

    #[test]
    fn extension_capped_at_14_chars_and_overlong_payload_tolerated() {
        // 16 extension characters make a 368-bit payload, over the
        // 360-bit Table 71 maximum. The decoder accepts it and reads
        // only the first 14 extension characters.
        let (bits, total) = build_type21(&Fields {
            name: b"TWENTY CHARACTER NAM",
            extension: b"ABCDEFGHIJKLMNOP",
            ..Fields::default()
        });
        assert_eq!(total, 368);
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, text("TWENTY CHARACTER NAMABCDEFGHIJKLMN"));
    }

    #[test]
    fn name_and_label_rows() {
        // (name field, extension, name, label). A name shorter than 20
        // characters is `@`-padded by the builder.
        type Row = (
            &'static [u8],
            &'static [u8],
            FieldState<String>,
            FieldState<String>,
        );
        let rows: [Row; 7] = [
            (
                b"NORTH CARDINAL BUOY ",
                b"NO 7",
                text("NORTH CARDINAL BUOY NO 7"),
                FieldState::NotAvailable,
            ),
            (
                b"NORTH CARDINAL",
                b"LB1",
                text("NORTH CARDINALLB1"),
                FieldState::NotAvailable,
            ),
            (
                b"NORTH CARDINAL",
                b"@@@LB1",
                text("NORTH CARDINAL"),
                text("LB1"),
            ),
            (b"", b"@@@LB1", FieldState::NotAvailable, text("LB1")),
            (b"", b"LB1", text("LB1"), FieldState::NotAvailable),
            (
                b"NORTH CARDINAL",
                b"@@@",
                text("NORTH CARDINAL"),
                FieldState::NotAvailable,
            ),
            (
                b"NORTH CARDINAL",
                b"@@LB1",
                text("NORTH CARDINAL@@LB1"),
                FieldState::NotAvailable,
            ),
        ];
        for (name, extension, expected_name, expected_label) in rows {
            let (bits, total) = build_type21(&Fields {
                name,
                extension,
                tail_spare_bits: alignment_spare(extension.len()),
                ..Fields::default()
            });
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            let case = core::str::from_utf8(extension).unwrap();
            assert_eq!(msg.name, expected_name, "name, extension {case:?}");
            assert_eq!(msg.label, expected_label, "label, extension {case:?}");
        }
    }

    /// Pins the armored form of a Type 21 payload whose extension is a
    /// label, so the Python unit test
    /// `test_aid_to_navigation_report_label` (bindings) can decode the
    /// same bits without a Python-side bit packer.
    #[test]
    fn label_payload_armors_to_known_string() {
        let (bits, total) = build_type21(&Fields {
            mmsi: 992_471_234,
            aton_type: 2,
            name: b"NORTH CARDINAL",
            extension: b"@@@LB1",
            tail_spare_bits: alignment_spare(6),
            ..Fields::default()
        });
        let armored = b"E>jO`hQ77a:4@1Pa24W0V00000000000000000000000000030d@";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    #[test]
    fn label_is_trimmed_and_capped_with_the_extension() {
        // 14 extension characters: the prefix and 11 of label, two of
        // them padding.
        let (bits, total) = build_type21(&Fields {
            name: b"TWENTY CHARACTER NAM",
            extension: b"@@@LIGHT 12 @@",
            tail_spare_bits: alignment_spare(14),
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, text("TWENTY CHARACTER NAM"));
        assert_eq!(msg.label, text("LIGHT 12"));
    }

    #[test]
    fn no_extension_gives_no_label() {
        let (bits, total) = build_type21(&Fields {
            name: b"RED BUOY 7",
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, text("RED BUOY 7"));
        assert_eq!(msg.label, FieldState::NotAvailable);
    }

    #[test]
    fn label_past_the_14_character_extension_is_cut() {
        // 16 extension characters make a 368-bit payload. The decoder
        // reads 14, the prefix and the first 11 of the label.
        let (bits, total) = build_type21(&Fields {
            name: b"TWENTY CHARACTER NAM",
            extension: b"@@@ABCDEFGHIJKLM",
            ..Fields::default()
        });
        assert_eq!(total, 368);
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, text("TWENTY CHARACTER NAM"));
        assert_eq!(msg.label, text("ABCDEFGHIJK"));
    }

    #[test]
    fn name_all_padding_is_not_available() {
        let (bits, total) = build_type21(&Fields {
            name: b"",
            extension: b"@@",
            tail_spare_bits: alignment_spare(2),
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, FieldState::NotAvailable);
    }

    #[test]
    fn virtual_aton_zero_dimensions_read_not_available() {
        let (bits, total) = build_type21(&Fields {
            aton_type: 30, // special mark
            virtual_aton: true,
            to_bow: 0,
            to_stern: 0,
            to_port: 0,
            to_starboard: 0,
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert!(msg.virtual_aton);
        assert_eq!(msg.dimensions, dimensions_not_available());
    }

    #[test]
    fn over_range_dimensions_are_bounds_and_neighbours_values() {
        let (bits, total) = build_type21(&Fields {
            to_bow: sentinel::DIMENSION_LONG_OVER_RANGE,
            to_stern: 510,
            to_port: sentinel::DIMENSION_SHORT_OVER_RANGE,
            to_starboard: 62,
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(
            msg.dimensions,
            Dimensions {
                to_bow_m: FieldState::AtLeast(511),
                to_stern_m: FieldState::Value(510),
                to_port_m: FieldState::AtLeast(63),
                to_starboard_m: FieldState::Value(62),
            }
        );
    }

    #[test]
    fn every_not_available_code_decodes_to_not_available() {
        let (bits, total) = build_type21(&Fields {
            lon_raw: sentinel::LON_NOT_AVAILABLE,
            lat_raw: sentinel::LAT_NOT_AVAILABLE,
            epfd: 0,
            timestamp: sentinel::TIMESTAMP_NOT_AVAILABLE,
            ..Fields::default()
        });
        let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
        assert_eq!(msg.name, FieldState::NotAvailable);
        assert_eq!(msg.longitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.latitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.dimensions, dimensions_not_available());
        assert_eq!(msg.epfd, FieldState::NotAvailable);
        assert_eq!(msg.timestamp, FieldState::NotAvailable);
    }

    #[test]
    fn longitude_and_latitude_rows() {
        let east = 180 * 600_000;
        for (raw, expected) in [
            (east, FieldState::Value(180.0)),
            (-east, FieldState::Value(-180.0)),
            (east + 1, FieldState::Invalid(undefined(east + 1))),
            (sentinel::LON_NOT_AVAILABLE, FieldState::NotAvailable),
        ] {
            let (bits, total) = build_type21(&Fields {
                lon_raw: raw,
                ..Fields::default()
            });
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            assert_eq!(msg.longitude_deg, expected, "lon raw {raw}");
        }
        let north = 90 * 600_000;
        for (raw, expected) in [
            (north, FieldState::Value(90.0)),
            (-north, FieldState::Value(-90.0)),
            (-north - 1, FieldState::Invalid(undefined(-north - 1))),
            (sentinel::LAT_NOT_AVAILABLE, FieldState::NotAvailable),
        ] {
            let (bits, total) = build_type21(&Fields {
                lat_raw: raw,
                ..Fields::default()
            });
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            assert_eq!(msg.latitude_deg, expected, "lat raw {raw}");
        }
    }

    #[test]
    fn epfd_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(EpfdType::Gps)),
            (9, FieldState::Value(EpfdType::Bds)),
            (10, FieldState::Invalid(undefined(10))),
            (11, FieldState::Invalid(undefined(11))),
            (12, FieldState::Value(EpfdType::IntegratedPnt)),
            (13, FieldState::Value(EpfdType::InertialNavigation)),
            (14, FieldState::Value(EpfdType::TerrestrialRadioNavigation)),
            (15, FieldState::Value(EpfdType::InternalGnss)),
        ] {
            let (bits, total) = build_type21(&Fields {
                epfd: raw,
                ..Fields::default()
            });
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            assert_eq!(msg.epfd, expected, "raw {raw}");
        }
    }

    #[test]
    fn timestamp_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(Timestamp::Second(0))),
            (59, FieldState::Value(Timestamp::Second(59))),
            (sentinel::TIMESTAMP_NOT_AVAILABLE, FieldState::NotAvailable),
            (
                sentinel::TIMESTAMP_MANUAL_INPUT,
                FieldState::Value(Timestamp::PositioningStatus(PositioningStatus::ManualInput)),
            ),
            (
                sentinel::TIMESTAMP_INOPERATIVE,
                FieldState::Value(Timestamp::PositioningStatus(PositioningStatus::Inoperative)),
            ),
        ] {
            let (bits, total) = build_type21(&Fields {
                timestamp: raw,
                ..Fields::default()
            });
            let msg = decode_aid_to_navigation_report(&bits, total).unwrap();
            assert_eq!(msg.timestamp, expected, "raw {raw}");
        }
    }

    #[test]
    fn aton_type_all_32_codes_round_trip() {
        for code in 0u8..32 {
            let t = AtonType::from_u5(code);
            assert_eq!(t.code(), code);
            assert_eq!(t.is_fixed(), (5..=19).contains(&code), "code {code}");
            assert_eq!(t.is_floating(), (20..=31).contains(&code), "code {code}");
            if code < 5 {
                assert!(!t.is_fixed() && !t.is_floating(), "code {code}");
            }
        }
        // The mask drops bits above the field width.
        assert_eq!(AtonType::from_u5(0b10_0000 | 31), AtonType::LightVessel);
        assert_eq!(AtonType::NotSpecified.code(), 0);
        assert_eq!(AtonType::LightVessel.code(), 31);
    }

    #[test]
    fn a_numeric_cast_of_an_aton_type_is_its_code() {
        for code in 0u8..32 {
            assert_eq!(AtonType::from_u5(code) as u8, code);
        }
    }

    #[test]
    fn too_short_payload_is_rejected() {
        let (bits, _) = build_type21(&Fields::default());
        match decode_aid_to_navigation_report(&bits, AID_TO_NAVIGATION_REPORT_BITS - 1) {
            Err(AisError::PayloadTooShort) => {}
            other => panic!("expected PayloadTooShort, got {other:?}"),
        }
    }

    /// A recorded sentence: pyais `tests/test_decode.py` (MIT) has it
    /// in `test_issue_46_b`, and its issue 46 quotes it from a
    /// reporter's records. A Type 21 of 268 bits (MMSI 995036013,
    /// `STDB CUT 2`) that ends with the AtoN status: the RAIM,
    /// virtual-AtoN and assigned-mode flags and the spare bit are
    /// missing.
    #[test]
    fn a_recorded_type_21_of_268_bits_is_below_the_floor() {
        let raw = parse_raw(b"!AIVDM,1,1,,B,E>lt;KLab21@1bb@I@@@@@@@@@@D8k2tnmvs000003v0@,2*52");
        let header = crate::parse_aivdm_wrapper(&raw).unwrap();
        assert_eq!(
            header.payload.len() * 6 - usize::from(header.fill_bits),
            268
        );
        match crate::decode(&raw) {
            Err(AisError::PayloadTooShort) => {}
            other => panic!("expected PayloadTooShort, got {other:?}"),
        }
    }

    /// gpsd `test/sample.aivdm` T21-1 (BSD-2-Clause) through a typed
    /// parser over a streaming source: two fragments, 346 bits (fill 2
    /// where 4 would byte-align). Values from its `.chk` file: aid 20, name
    /// `CHINA ROSE MURPHY EXPRESS ALERT` (20 + 12 characters, the
    /// extension ending in `@`), 122.698592°W 47.920618°N, dims
    /// 5/5/5/5, EPFD GPS, second 50, status 165.
    #[test]
    fn gpsd_vector_t21_1_two_fragments() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let frag1 = build_aivdm(
            2,
            1,
            Some(5),
            Some(b'B'),
            b"E1mg=5J1T4W0h97aRh6ba84<h2d;W:Te=eLvH50```q",
            0,
        );
        let frag2 = build_aivdm(2, 2, Some(5), Some(b'B'), b":D44QDlp0C1DU00", 2);
        p.feed(&frag1);
        p.feed(b"\r\n");
        p.feed(&frag2);
        p.feed(b"\r\n");

        let msg = p.next_message().unwrap().unwrap();
        let AisMessageBody::Type21(aton) = msg.body else {
            panic!("expected Type21, got {:?}", msg.body);
        };
        assert_eq!(aton.mmsi, 123_456_789);
        assert_eq!(aton.aton_type, AtonType::CardinalMarkNorth);
        assert!(aton.aton_type.is_floating());
        assert_eq!(aton.name, text("CHINA ROSE MURPHY EXPRESS ALERT"));
        assert!(!aton.position_accuracy);
        assert!((aton.longitude_deg.value().unwrap() + 122.698_592).abs() < 1e-6);
        assert!((aton.latitude_deg.value().unwrap() - 47.920_618).abs() < 1e-6);
        assert_eq!(
            aton.dimensions,
            Dimensions {
                to_bow_m: FieldState::Value(5),
                to_stern_m: FieldState::Value(5),
                to_port_m: FieldState::Value(5),
                to_starboard_m: FieldState::Value(5),
            }
        );
        assert_eq!(aton.epfd, FieldState::Value(EpfdType::Gps));
        assert_eq!(aton.timestamp, FieldState::Value(Timestamp::Second(50)));
        assert!(!aton.off_position);
        assert_eq!(aton.aton_status, 165);
        assert!(!aton.raim);
        assert!(!aton.virtual_aton);
        assert!(!aton.assigned_flag);
        assert!(p.next_message().is_none());
    }

    /// gpsd `test/sample.aivdm` T21-2 (BSD-2-Clause): 368 bits, over
    /// the 360-bit maximum, with a 16-character all-`@` extension.
    ///
    /// Trailing-trim policy: the crate trims only the tail of the
    /// joined name, so the embedded `@` in the raw 20-character field
    /// survives and the name is `IBC G BUOY@?????????`. gpsd stops at
    /// the first `@` and reports `IBC G BUOY`; that is a presentation
    /// choice this decoder deliberately does not make.
    #[test]
    fn gpsd_vector_t21_2_overlong() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let frag1 = build_aivdm(
            2,
            1,
            Some(8),
            Some(b'B'),
            b"E03l90w4Q1h3h1:WdPOwwwwwwwwlQdn`:e55020@@@gP0000000000000000",
            0,
        );
        let frag2 = build_aivdm(2, 2, Some(8), Some(b'B'), b"00", 4);
        p.feed(&frag1);
        p.feed(b"\r\n");
        p.feed(&frag2);
        p.feed(b"\r\n");

        let msg = p.next_message().unwrap().unwrap();
        let AisMessageBody::Type21(aton) = msg.body else {
            panic!("expected Type21, got {:?}", msg.body);
        };
        assert_eq!(aton.mmsi, 4_000_003);
        assert_eq!(aton.aton_type, AtonType::SpecialMark);
        assert_eq!(aton.name, text("IBC G BUOY@?????????"));
        assert!(aton.position_accuracy);
        assert!((aton.longitude_deg.value().unwrap() - 126.572_226_7).abs() < 1e-6);
        assert!((aton.latitude_deg.value().unwrap() - 37.414_466_7).abs() < 1e-6);
        assert_eq!(
            aton.dimensions,
            Dimensions {
                to_bow_m: FieldState::Value(2),
                to_stern_m: FieldState::Value(2),
                to_port_m: FieldState::Value(2),
                to_starboard_m: FieldState::Value(2),
            }
        );
        assert_eq!(aton.epfd, FieldState::Value(EpfdType::Gps));
        assert_eq!(aton.timestamp, FieldState::Value(Timestamp::Second(31)));
        assert_eq!(aton.aton_status, 0);
    }

    #[test]
    fn payload_of_another_message_type_fails() {
        // At the floor, and at 8 bits where the payload is too short as well.
        for got in [5u8, 19] {
            for total_bits in [AID_TO_NAVIGATION_REPORT_BITS, 8] {
                let (bits, total) = payload_of_type(got, total_bits);
                assert_eq!(
                    decode_aid_to_navigation_report(&bits, total),
                    Err(AisError::WrongMessageType { got }),
                    "Type {got} at {total_bits} bits"
                );
            }
        }
    }
}
