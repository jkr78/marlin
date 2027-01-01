//! Class B static data — AIS message Type 24, Parts A and B.
//!
//! Per ITU-R M.1371-6 §A7-3.22, Type 24 splits into two separate AIS
//! messages (not multi-sentence fragments): Part A carries the
//! vessel name, Part B carries ship type, the identification field
//! (read as a vendor ID and as a manufacturer ID, see
//! [`ManufacturerId`]), call sign,
//! dimensions (or a mother-ship MMSI, see [`Type24BExtent`]), EPFD
//! type and VDES capabilities. The two parts share an MMSI but may
//! arrive minutes apart.
//!
//! This crate emits [`StaticDataB24A`] and [`StaticDataB24B`] as
//! independent messages and does **not** pair them. A higher layer
//! can pair by MMSI if desired.

use alloc::string::String;

use marlin_field::FieldState;

use crate::shared_types::{
    check_floor, check_message_type, is_auxiliary_craft_mmsi, read_dimensions, read_epfd, sentinel,
    trim_ais_string, whole_u8, Dimensions, EpfdType, Partition,
};
use crate::ship_type::read_ship_type;
use crate::{AisError, BitReader, ShipType};

/// Spec-canonical bit count for Type 24 Part A (ITU-R M.1371-6
/// §A7-3.22, Table 76):
/// 6 `msg_type` + 2 `repeat_indicator` + 30 `mmsi` + 2 `part` + 120 `name`
/// = **160**.
pub const STATIC_DATA_B_24A_BITS: usize = 160;

/// Spec-canonical bit count for Type 24 Part B (ITU-R M.1371-6
/// §A7-3.22, Table 77):
/// 40-bit header + 8 `ship_type` + 42 `vendor_id` (the bits of
/// `manufacturer_id` too) + 42 `callsign` + 30 `dimensions` + 4 `EPFD` +
/// 2 `vdes_capabilities` = **168**.
pub const STATIC_DATA_B_24B_BITS: usize = 168;

/// Bits before the part number: the message type, the repeat indicator
/// and the MMSI.
const PART_NUMBER_OFFSET_BITS: usize = 38;

/// Width of the part number.
const PART_NUMBER_BITS: usize = 2;

/// Part number of a Part A.
const PART_A: u64 = 0;

/// Part number of a Part B.
const PART_B: u64 = 1;

/// Characters in the vendor ID.
const VENDOR_ID_CHARS: usize = 7;

/// Characters in the mnemonic code of a manufacturer ID.
const MNEMONIC_CODE_CHARS: usize = 3;

/// Unit model code, 4 bits: 0 not available, 1..=15 a value. Table 78
/// does not use 0, which is what a station with no model code sends.
const UNIT_MODEL_CODE: Partition<u8> = Partition {
    not_available: sentinel::UNIT_MODEL_CODE_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 1..=15,
    scale: whole_u8,
};

/// Unit serial number, 20 bits: 0 not available, every other code a
/// value.
const UNIT_SERIAL_NUMBER: Partition<u32> = Partition {
    not_available: sentinel::UNIT_SERIAL_NUMBER_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 1..=(1 << 20) - 1,
    scale: serial_number,
};

/// Decoded Type 24 Part A — vessel name only.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StaticDataB24A {
    /// Maritime Mobile Service Identity.
    pub mmsi: u32,
    /// Vessel name (up to 20 characters). Not available on all-padding.
    pub vessel_name: FieldState<String>,
}

/// What the 30-bit extent field of a Type 24 Part B holds, decided by
/// the MMSI prefix (ADR-0002).
///
/// This crate decodes wire fields without interpreting them; this field
/// is the single exception. For an auxiliary craft (`98MIDxxxx`, see
/// [`is_auxiliary_craft_mmsi`]) the bits hold the mother ship's MMSI;
/// read as dimensions they were wrong for every such craft and the
/// caller could not repair them without re-packing the bits. The rule
/// is the USCG MMSI-format convention as gpsd implements it;
/// ITU-R M.1371-6 Table 77 does not state it, nor did edition 5.
///
/// Both arms keep the 30 bits recoverable: `MothershipMmsi` is a plain
/// field holding them verbatim and `Dimensions` carries a field state
/// per member. Exhaustive: the discriminator is a fixed MMSI-prefix
/// rule, so no third arm can appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type24BExtent {
    /// Dimensions A/B/C/D, for every MMSI that is not an auxiliary craft.
    Dimensions(Dimensions),
    /// MMSI of the mother ship, for auxiliary-craft MMSIs.
    MothershipMmsi(u32),
}

/// Which parts of the VHF data exchange system (VDES, Recommendation
/// ITU-R M.2092) a station declares it supports beyond AIS: the last
/// two bits of Type 24 Part B (ITU-R M.1371-6 Table 77). Each code
/// adds one part to the code before it. Exhaustive: all four codes of
/// the two bits are assigned.
///
/// Edition 6 took the bits from the spare bits, which a station built
/// to an earlier edition sends as zero. Such a station reads as
/// [`AisOnly`](Self::AisOnly).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VdesCapabilities {
    /// 0 — AIS only.
    AisOnly,
    /// 1 — supports VDES ASM.
    Asm,
    /// 2 — supports VDES ASM and VDE-TER.
    AsmVdeTer,
    /// 3 — supports VDES ASM, VDE-TER and VDE-SAT.
    AsmVdeTerVdeSat,
}

impl VdesCapabilities {
    fn from_u2(v: u8) -> Self {
        match v & 0b11 {
            1 => Self::Asm,
            2 => Self::AsmVdeTer,
            3 => Self::AsmVdeTerVdeSat,
            // Code 0; after the 2-bit mask nothing else reaches here.
            _ => Self::AisOnly,
        }
    }
}

/// The 42-bit identification field of Type 24 Part B as edition 4 of
/// ITU-R M.1371 and every edition after it define it (ITU-R M.1371-6
/// Table 78): one field state per member, each member its own wire
/// field.
///
/// Editions 2 and 3 defined the same 42 bits as seven characters of
/// text, which [`StaticDataB24B::vendor_id`] reads. Stations of both
/// kinds are on the air and a Type 24 does not say which edition its
/// sender follows, so the crate decodes the bits both ways every time
/// and does not judge which reading the station meant (ADR-0025).
///
/// From a station that sends text, `mnemonic_code` is the first three
/// characters of its vendor ID, and `unit_model_code` and
/// `unit_serial_number` are the bits of the last four read as numbers:
/// every unit that sends `TRUEHDG` shows model code 1 and serial number
/// 295175. A serial number that many stations share is the sign of
/// such a station.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)] // three wire fields that fill their 42 bits
pub struct ManufacturerId {
    /// Mnemonic code of the manufacturer (up to 3 characters), which
    /// Table 78 asks to be the manufacturer's NMEA mnemonic code. The
    /// crate does not check it against a register. Not available on
    /// all-padding.
    pub mnemonic_code: FieldState<String>,
    /// Unit model code: 1 for a manufacturer's first model, counted up
    /// with each new model and back to 1 after 15. Not available on
    /// `0`, which Table 78 does not use and a station with no model
    /// code sends.
    pub unit_model_code: FieldState<u8>,
    /// Unit serial number (20 bits). Binary where the manufacturer's
    /// serial number is all digits; otherwise coded as the
    /// manufacturer's manual says. Not available on `0`, the serial
    /// number's share of the all-`@` field that editions 2 to 5 gave as
    /// not available; no edition gives the serial number a not-available
    /// code of its own.
    pub unit_serial_number: FieldState<u32>,
}

/// Decoded Type 24 Part B — ship type, vendor ID and manufacturer ID,
/// call sign, extent (dimensions or mother-ship MMSI), EPFD type and
/// VDES capabilities.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StaticDataB24B {
    /// Maritime Mobile Service Identity.
    pub mmsi: u32,
    /// Ship type (ITU-R M.1371-6 Table 51). A value on 1..=99, where a
    /// code the table reserves keeps the ship category of its group.
    /// Not available on `0`; invalid, with the raw code, on 100..=255.
    pub ship_type: FieldState<ShipType>,
    /// Vendor ID (up to 7 characters): the 42-bit identification field
    /// read as text, which is how editions 2 and 3 defined it and how
    /// their stations send it (`TRUEHDG`, `GARMIN`). Not available on
    /// all-padding, as editions 2 to 5 stated it; edition 6 states no
    /// not-available value. From a station of edition 4 or
    /// later only the first three characters are text; see
    /// [`manufacturer_id`](Self::manufacturer_id).
    pub vendor_id: FieldState<String>,
    /// Manufacturer ID: the same 42 bits as `vendor_id`, read as
    /// edition 4 and later define them. See [`ManufacturerId`] for how
    /// the two readings stand to each other.
    pub manufacturer_id: ManufacturerId,
    /// Call sign (up to 7 characters). Not available on all-padding.
    pub call_sign: FieldState<String>,
    /// Vessel dimensions, or the mother ship's MMSI for an auxiliary
    /// craft. See [`Type24BExtent`].
    pub extent: Type24BExtent,
    /// Electronic position-fixing device type (bits 162–165). Not
    /// available on `0`; invalid with the raw code on the reserved codes
    /// `10` and `11`.
    pub epfd: FieldState<EpfdType>,
    /// VDES capabilities (bits 166–167). A station built before
    /// edition 6 sends spare bits here, which read as `AisOnly`.
    pub vdes_capabilities: VdesCapabilities,
}

/// Dispatch result from [`decode_static_data_b`].
///
/// `#[non_exhaustive]` because part numbers 2 and 3 are reserved, and
/// an edition that assigns one adds a variant. `Reserved` is
/// `#[non_exhaustive]` too, so that it can gain a field: a pattern on
/// it ends in `..`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum StaticDataB {
    /// Part A content.
    PartA(StaticDataB24A),
    /// Part B content.
    PartB(StaticDataB24B),
    /// Reserved part numbers (2 and 3). The MMSI is preserved; the
    /// payload is otherwise opaque to this crate.
    #[non_exhaustive]
    Reserved {
        /// Preserved MMSI so callers can correlate with other messages.
        mmsi: u32,
        /// The part number of the payload: 2 or 3.
        #[doc(alias = "part_code")]
        part_number: u8,
    },
}

/// Decode a Type 24 payload, dispatching on the 2-bit part-number
/// field (bits 38–39) to the appropriate part-specific decoder.
///
/// The dispatcher uses the Part A floor (160 bits) as its own; the
/// part decoder it dispatches to has its own (168 for Part B). A
/// payload below 160 bits fails against 160 whatever its part, and a
/// Part B of 160 to 167 bits against 168. It takes
/// every part number, so it never returns
/// [`AisError::WrongPartNumber`]. Bits past 160 of a Part A and past
/// 168 of a Part B are ignored.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is not a Type 24.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 160`, or if the
///   payload is a Part B and `total_bits < 168`.
pub fn decode_static_data_b(bits: &[u8], total_bits: usize) -> Result<StaticDataB, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[24])?;
    check_floor(msg_type, total_bits, STATIC_DATA_B_24A_BITS)?;
    let mut peek = BitReader::new(bits, total_bits);
    peek.skip(6); // message type, checked above
    peek.skip(2); // repeat indicator
    let mmsi_preview = peek.u(30);
    let part = peek.u(PART_NUMBER_BITS);

    match part {
        PART_A => decode_static_data_b_24a(bits, total_bits).map(StaticDataB::PartA),
        PART_B => decode_static_data_b_24b(bits, total_bits).map(StaticDataB::PartB),
        other => Ok(StaticDataB::Reserved {
            mmsi: (mmsi_preview & 0xFFFF_FFFF) as u32,
            part_number: (other & 0x03) as u8,
        }),
    }
}

/// Decode a Type 24 Part A payload (vessel name).
///
/// Use [`decode_static_data_b`] to decode whichever part a payload
/// holds. Bits past 160 are ignored.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is not a Type 24.
/// - [`AisError::WrongPartNumber`] if its part number is not 0.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 160`.
pub fn decode_static_data_b_24a(
    bits: &[u8],
    total_bits: usize,
) -> Result<StaticDataB24A, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[24])?;
    check_part_number(bits, total_bits, PART_A)?;
    check_floor(msg_type, total_bits, STATIC_DATA_B_24A_BITS)?;
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    r.skip(PART_NUMBER_BITS); // part number, checked above
    let vessel_name = trim_ais_string(r.string(20));
    // Remaining bits are spare / padding in Part A.
    Ok(StaticDataB24A { mmsi, vessel_name })
}

/// Decode a Type 24 Part B payload.
///
/// Bits past 168 are ignored.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is not a Type 24.
/// - [`AisError::WrongPartNumber`] if its part number is not 1.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 168`.
pub fn decode_static_data_b_24b(
    bits: &[u8],
    total_bits: usize,
) -> Result<StaticDataB24B, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[24])?;
    check_part_number(bits, total_bits, PART_B)?;
    check_floor(msg_type, total_bits, STATIC_DATA_B_24B_BITS)?;
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    r.skip(PART_NUMBER_BITS); // part number, checked above
    let ship_type = read_ship_type(&mut r);
    // One 42-bit field, read both ways (ADR-0025): `text_reader` reads
    // it again from the same bit as seven characters.
    let mut text_reader = r.clone();
    let manufacturer_id = ManufacturerId {
        mnemonic_code: trim_ais_string(r.string(MNEMONIC_CODE_CHARS)),
        unit_model_code: UNIT_MODEL_CODE.read(r.u(4)),
        unit_serial_number: UNIT_SERIAL_NUMBER.read(r.u(20)),
    };
    let vendor_id = trim_ais_string(text_reader.string(VENDOR_ID_CHARS));
    let call_sign = trim_ais_string(r.string(7));
    let extent = if is_auxiliary_craft_mmsi(mmsi) {
        Type24BExtent::MothershipMmsi((r.u(30) & 0xFFFF_FFFF) as u32)
    } else {
        Type24BExtent::Dimensions(read_dimensions(&mut r))
    };
    let epfd = read_epfd(&mut r);
    let vdes_capabilities = VdesCapabilities::from_u2((r.u(2) & 0b11) as u8);
    Ok(StaticDataB24B {
        mmsi,
        ship_type,
        vendor_id,
        manufacturer_id,
        call_sign,
        extent,
        epfd,
        vdes_capabilities,
    })
}

/// Fail a Type 24 payload whose part number is not `takes`. A payload
/// too short to hold the part number has none to compare and passes:
/// read past its end, the bits would give a part number nobody sent.
/// It is below the floor of either part, which the part decoder checks
/// next.
fn check_part_number(bits: &[u8], total_bits: usize, takes: u64) -> Result<(), AisError> {
    if total_bits < PART_NUMBER_OFFSET_BITS + PART_NUMBER_BITS {
        return Ok(());
    }
    let mut r = BitReader::new(bits, total_bits);
    r.skip(PART_NUMBER_OFFSET_BITS); // message type, repeat indicator, MMSI
    let got = r.u(PART_NUMBER_BITS);
    if got == takes {
        return Ok(());
    }
    Err(AisError::WrongPartNumber {
        got: (got & 0b11) as u8,
    })
}

/// A 20-bit unit serial number as `u32`. Partitioned to the 20-bit
/// range, so the fallback is unreachable.
fn serial_number(raw: i64) -> u32 {
    u32::try_from(raw).unwrap_or(u32::MAX)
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
    use super::*;
    use crate::testing::{
        armor_encode, parse_raw, payload_of_type, sentence_bits, ship_type, text, undefined,
        write_ais_str, BitWriter,
    };
    use crate::AisMessageBody;

    fn build_part_a(mmsi: u32, name: &[u8]) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 24); // msg_type = 24
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(mmsi));
        w.u(2, 0); // part A
        write_ais_str(&mut w, name, 20);
        // Total: 6 + 2 + 30 + 2 + 120 = 160 bits per ITU-R M.1371-6 §A7-3.22, Table 76.
        w.finish()
    }

    /// The 30-bit extent field packed as dimensions A/B/C/D in wire
    /// order (9 + 9 + 6 + 6 bits).
    fn dimension_bits(bow: u16, stern: u16, port: u8, starboard: u8) -> u64 {
        (u64::from(bow) << 21)
            | (u64::from(stern) << 12)
            | (u64::from(port) << 6)
            | u64::from(starboard)
    }

    /// The 42-bit identification field, written one of the two ways a
    /// station sends it.
    enum Identification {
        /// Seven characters of text, as editions 2 and 3 define the field.
        Text(&'static [u8]),
        /// The three fields of Table 78.
        Parts {
            mnemonic: &'static [u8],
            model: u8,
            serial: u32,
        },
    }

    /// Every Table 77 field a test may want to vary. `extent_bits` is the
    /// raw 30-bit field: dimensions via [`dimension_bits`] or a
    /// mother-ship MMSI verbatim.
    struct Fields {
        mmsi: u32,
        ship_type: u8,
        identification: Identification,
        callsign: &'static [u8],
        extent_bits: u64,
        epfd: u8,
        vdes: u8,
    }

    impl Default for Fields {
        fn default() -> Self {
            Self {
                mmsi: 123_456_789,
                ship_type: 37,
                identification: Identification::Text(b"VND1234"),
                callsign: b"CS001",
                extent_bits: dimension_bits(30, 10, 5, 3),
                epfd: 0,
                vdes: 0,
            }
        }
    }

    fn build_part_b(f: &Fields) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, u64::from(f.mmsi));
        w.u(2, 1); // part B
        w.u(8, u64::from(f.ship_type));
        match f.identification {
            Identification::Text(vendor) => write_ais_str(&mut w, vendor, VENDOR_ID_CHARS),
            Identification::Parts {
                mnemonic,
                model,
                serial,
            } => {
                write_ais_str(&mut w, mnemonic, MNEMONIC_CODE_CHARS);
                w.u(4, u64::from(model));
                w.u(20, u64::from(serial));
            }
        }
        write_ais_str(&mut w, f.callsign, 7);
        w.u(30, f.extent_bits);
        w.u(4, u64::from(f.epfd));
        w.u(2, u64::from(f.vdes)); // total 168
        w.finish()
    }

    fn decode_b(f: &Fields) -> StaticDataB24B {
        let (bits, total) = build_part_b(f);
        decode_static_data_b_24b(&bits, total).unwrap()
    }

    /// The Part B of a whole sentence recorded off the air, through the
    /// envelope, the armor and the dispatch on the message type.
    fn decode_recorded(sentence: &[u8]) -> StaticDataB24B {
        match crate::decode(&parse_raw(sentence)).unwrap().body {
            AisMessageBody::Type24B(part_b) => part_b,
            other => panic!("expected Type24B, got {other:?}"),
        }
    }

    #[test]
    fn part_a_decodes_vessel_name() {
        let (bits, total) = build_part_a(123_456_789, b"MY VESSEL");
        let msg = decode_static_data_b_24a(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 123_456_789);
        assert_eq!(msg.vessel_name, text("MY VESSEL"));
    }

    #[test]
    fn part_b_decodes_all_fields() {
        let msg = decode_b(&Fields::default());
        assert_eq!(msg.mmsi, 123_456_789);
        assert_eq!(msg.ship_type, ship_type(37));
        assert_eq!(msg.vendor_id, text("VND1234"));
        // The same 42 bits: three characters, then the bits of "1234" as
        // a 4-bit and a 20-bit number.
        assert_eq!(
            msg.manufacturer_id,
            ManufacturerId {
                mnemonic_code: text("VND"),
                unit_model_code: FieldState::Value(12),
                unit_serial_number: FieldState::Value(470_260),
            }
        );
        assert_eq!(msg.call_sign, text("CS001"));
        assert_eq!(
            msg.extent,
            Type24BExtent::Dimensions(Dimensions {
                to_bow_m: FieldState::Value(30),
                to_stern_m: FieldState::Value(10),
                to_port_m: FieldState::Value(5),
                to_starboard_m: FieldState::Value(3),
            })
        );
        assert_eq!(msg.epfd, FieldState::NotAvailable);
    }

    #[test]
    fn part_b_every_not_available_code_decodes_to_not_available() {
        let msg = decode_b(&Fields {
            ship_type: 0,
            identification: Identification::Text(b""),
            callsign: b"",
            extent_bits: 0,
            epfd: 0,
            ..Fields::default()
        });
        assert_eq!(msg.ship_type, FieldState::NotAvailable);
        assert_eq!(msg.vendor_id, FieldState::NotAvailable);
        assert_eq!(
            msg.manufacturer_id,
            ManufacturerId {
                mnemonic_code: FieldState::NotAvailable,
                unit_model_code: FieldState::NotAvailable,
                unit_serial_number: FieldState::NotAvailable,
            }
        );
        assert_eq!(msg.call_sign, FieldState::NotAvailable);
        assert_eq!(
            msg.extent,
            Type24BExtent::Dimensions(Dimensions {
                to_bow_m: FieldState::NotAvailable,
                to_stern_m: FieldState::NotAvailable,
                to_port_m: FieldState::NotAvailable,
                to_starboard_m: FieldState::NotAvailable,
            })
        );
        assert_eq!(msg.epfd, FieldState::NotAvailable);
    }

    #[test]
    fn part_b_ship_type_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, ship_type(1)),
            (8, ship_type(8)), // reserved, and still a value
            (19, ship_type(19)),
            (38, ship_type(38)),
            (85, ship_type(85)),
            (99, ship_type(99)),
            (100, FieldState::Invalid(undefined(100))),
            (199, FieldState::Invalid(undefined(199))),
            (200, FieldState::Invalid(undefined(200))),
            (255, FieldState::Invalid(undefined(255))),
        ] {
            let msg = decode_b(&Fields {
                ship_type: raw,
                ..Fields::default()
            });
            assert_eq!(msg.ship_type, expected, "raw {raw}");
        }
    }

    #[test]
    fn part_b_unit_model_code_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable), // the code Table 78 does not use
            (1, FieldState::Value(1)),
            (15, FieldState::Value(15)),
        ] {
            let msg = decode_b(&Fields {
                identification: Identification::Parts {
                    mnemonic: b"SMT",
                    model: raw,
                    serial: 1,
                },
                ..Fields::default()
            });
            assert_eq!(msg.manufacturer_id.unit_model_code, expected, "raw {raw}");
            // Its neighbours on the wire are read apart from it.
            assert_eq!(msg.manufacturer_id.mnemonic_code, text("SMT"));
            assert_eq!(msg.manufacturer_id.unit_serial_number, FieldState::Value(1));
        }
    }

    #[test]
    fn part_b_unit_serial_number_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(1)),
            (1_048_575, FieldState::Value(1_048_575)), // all 20 bits set
        ] {
            let msg = decode_b(&Fields {
                identification: Identification::Parts {
                    mnemonic: b"SMT",
                    model: 1,
                    serial: raw,
                },
                ..Fields::default()
            });
            assert_eq!(
                msg.manufacturer_id.unit_serial_number, expected,
                "raw {raw}"
            );
            assert_eq!(msg.manufacturer_id.unit_model_code, FieldState::Value(1));
        }
    }

    /// A mnemonic code is trimmed like every AIS string, and its three
    /// characters are read apart from the model code that follows them.
    #[test]
    fn part_b_mnemonic_code_rows() {
        for (wire, expected) in [
            (&b"SMT"[..], text("SMT")),
            (b"SM@", text("SM")),
            (b"S  ", text("S")),
            (b"3SN", text("3SN")), // NMEA assigns codes with a digit
            (b"@@@", FieldState::NotAvailable),
            (b"   ", FieldState::NotAvailable),
        ] {
            let msg = decode_b(&Fields {
                identification: Identification::Parts {
                    mnemonic: wire,
                    model: 1,
                    serial: 1,
                },
                ..Fields::default()
            });
            assert_eq!(msg.manufacturer_id.mnemonic_code, expected, "wire {wire:?}");
            assert_eq!(msg.manufacturer_id.unit_model_code, FieldState::Value(1));
            assert_eq!(msg.manufacturer_id.unit_serial_number, FieldState::Value(1));
        }
    }

    /// The crate reads the 42 bits both ways and does not judge
    /// (ADR-0025). These sentences were recorded off the air. The first
    /// two stations send seven characters of text, as editions 2 and 3
    /// define the field, so their model code and serial number are the
    /// bits of the last four characters. The third sends the three
    /// fields of edition 4 and later, so the last four characters of
    /// its vendor ID are the bits of two numbers. The fourth sends the
    /// mnemonic code alone and the fifth nothing.
    ///
    /// The first and the fifth are from gpsd
    /// `test/daemon/ais-nmea-type6-fid55.log` and the third from its
    /// `test/daemon/ais-raw-messages.log` (BSD-2-Clause), the second
    /// from libais `test/test_data.py` (Apache-2.0) and the fourth from
    /// pyais `tests/nmea-sample` (MIT).
    #[test]
    fn part_b_recorded_sentences_read_both_ways() {
        for (sentence, vendor_id, mnemonic_code, unit_model_code, unit_serial_number) in [
            (
                &b"!AIVDM,1,1,,A,H3`hB<4TDBE5847@5plil010<320,0*56"[..],
                text("TRUEHDG"),
                text("TRU"),
                FieldState::Value(1),
                FieldState::Value(295_175),
            ),
            (
                b"!AIVDM,1,1,,B,H3pro:4q3?=1B0000000000P7220,0*59",
                text("COMAR"),
                text("COM"),
                FieldState::NotAvailable,
                FieldState::Value(335_872),
            ),
            (
                b"!AIVDM,1,1,,B,H5O<UmTUC=D5m07G4=qplq0p8440,0*6D",
                text("SMTE5@G"),
                text("SMT"),
                FieldState::Value(1),
                FieldState::Value(479_239),
            ),
            (
                b"!AIVDM,1,1,,A,H7P<1>4UB1I0000F=Aqpoo2P2220,0*3A",
                text("RAY"),
                text("RAY"),
                FieldState::NotAvailable,
                FieldState::NotAvailable,
            ),
            (
                b"!AIVDM,1,1,,B,H3n5gB4U0000000<5pqni01H2320,0*34",
                FieldState::NotAvailable,
                FieldState::NotAvailable,
                FieldState::NotAvailable,
                FieldState::NotAvailable,
            ),
        ] {
            let msg = decode_recorded(sentence);
            let at = core::str::from_utf8(sentence).unwrap();
            assert_eq!(msg.vendor_id, vendor_id, "{at}");
            assert_eq!(
                msg.manufacturer_id,
                ManufacturerId {
                    mnemonic_code,
                    unit_model_code,
                    unit_serial_number,
                },
                "{at}"
            );
        }
    }

    #[test]
    fn part_b_dimension_rows() {
        let msg = decode_b(&Fields {
            extent_bits: dimension_bits(511, 510, 63, 62),
            ..Fields::default()
        });
        assert_eq!(
            msg.extent,
            Type24BExtent::Dimensions(Dimensions {
                to_bow_m: FieldState::AtLeast(511),
                to_stern_m: FieldState::Value(510),
                to_port_m: FieldState::AtLeast(63),
                to_starboard_m: FieldState::Value(62),
            })
        );
        let msg = decode_b(&Fields {
            extent_bits: dimension_bits(1, 0, 1, 0),
            ..Fields::default()
        });
        assert_eq!(
            msg.extent,
            Type24BExtent::Dimensions(Dimensions {
                to_bow_m: FieldState::Value(1),
                to_stern_m: FieldState::NotAvailable,
                to_port_m: FieldState::Value(1),
                to_starboard_m: FieldState::NotAvailable,
            })
        );
    }

    #[test]
    fn part_b_vdes_capabilities_rows() {
        for (raw, expected) in [
            (0u8, VdesCapabilities::AisOnly),
            (1, VdesCapabilities::Asm),
            (2, VdesCapabilities::AsmVdeTer),
            (3, VdesCapabilities::AsmVdeTerVdeSat),
        ] {
            let msg = decode_b(&Fields {
                epfd: 15, // the four bits before it, all set
                vdes: raw,
                ..Fields::default()
            });
            assert_eq!(msg.vdes_capabilities, expected, "raw {raw}");
            assert_eq!(msg.epfd, FieldState::Value(EpfdType::InternalGnss));
        }
    }

    #[test]
    fn part_b_epfd_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(EpfdType::Gps)),
            (8, FieldState::Value(EpfdType::Galileo)),
            (9, FieldState::Value(EpfdType::Bds)),
            (10, FieldState::Invalid(undefined(10))),
            (11, FieldState::Invalid(undefined(11))),
            (12, FieldState::Value(EpfdType::IntegratedPnt)),
            (13, FieldState::Value(EpfdType::InertialNavigation)),
            (14, FieldState::Value(EpfdType::TerrestrialRadioNavigation)),
            (15, FieldState::Value(EpfdType::InternalGnss)),
        ] {
            let msg = decode_b(&Fields {
                epfd: raw,
                ..Fields::default()
            });
            assert_eq!(msg.epfd, expected, "raw {raw}");
        }
    }

    /// ADR-0002: for a `98MIDxxxx` auxiliary-craft MMSI the 30 extent
    /// bits are the mother ship's MMSI, surfaced verbatim.
    #[test]
    fn part_b_auxiliary_craft_mmsi_yields_mothership_mmsi() {
        let msg = decode_b(&Fields {
            mmsi: 987_654_321,
            extent_bits: 211_000_123,
            ..Fields::default()
        });
        assert_eq!(msg.extent, Type24BExtent::MothershipMmsi(211_000_123));
    }

    /// The branch is decided by the MMSI prefix alone: the same 30 bits
    /// under a non-auxiliary MMSI read as dimensions.
    #[test]
    fn part_b_non_auxiliary_mmsi_reads_same_bits_as_dimensions() {
        let msg = decode_b(&Fields {
            extent_bits: 211_000_123,
            ..Fields::default()
        });
        assert!(matches!(msg.extent, Type24BExtent::Dimensions(_)));
    }

    /// Pins the armored form of an auxiliary-craft Part B so the Python
    /// unit test `test_static_data_b24b_mothership_mmsi` (bindings) can
    /// decode the same bits without a Python-side bit packer. 168 bits
    /// armor to exactly 28 characters with zero fill bits.
    #[test]
    fn part_b_auxiliary_craft_payload_armors_to_known_string() {
        let (bits, total) = build_part_b(&Fields {
            mmsi: 987_654_321,
            extent_bits: 211_000_123,
            epfd: 1,
            ..Fields::default()
        });
        let armored = b"H>eq`dDUF>4ijkl3Chhi00<Tqds4";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    /// Pins the armored form of a Part B payload whose ship type is the
    /// regional-use code 100, so the Python unit test
    /// `test_ship_type_code_outside_the_table_decodes_to_invalid`
    /// (bindings) can decode the same bits without a Python-side bit
    /// packer.
    #[test]
    fn part_b_ship_type_100_payload_armors_to_known_string() {
        let (bits, total) = build_part_b(&Fields {
            ship_type: 100,
            ..Fields::default()
        });
        let armored = b"H1mg=5ETF>4ijkl3Chhi003h:530";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    /// Pins the armored form of a Part B payload with EPFD 9 (BDS) and
    /// VDES capabilities 3, so the Python unit test
    /// `test_static_data_b24b_edition_6_codes` (bindings) can decode the
    /// same bits without a Python-side bit packer.
    #[test]
    fn part_b_edition_6_payload_armors_to_known_string() {
        let (bits, total) = build_part_b(&Fields {
            epfd: 9,
            vdes: 3,
            ..Fields::default()
        });
        let armored = b"H1mg=5DUF>4ijkl3Chhi003h:53W";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    #[test]
    fn dispatcher_routes_part_a() {
        let (bits, total) = build_part_a(999, b"TESTNAME");
        match decode_static_data_b(&bits, total).unwrap() {
            StaticDataB::PartA(a) => {
                assert_eq!(a.mmsi, 999);
                assert_eq!(a.vessel_name, text("TESTNAME"));
            }
            other => panic!("expected PartA, got {other:?}"),
        }
    }

    #[test]
    fn dispatcher_routes_part_b() {
        let (bits, total) = build_part_b(&Fields {
            mmsi: 1,
            ship_type: 70,
            identification: Identification::Text(b"V"),
            callsign: b"C",
            extent_bits: dimension_bits(1, 1, 1, 1),
            epfd: 0,
            vdes: 0,
        });
        match decode_static_data_b(&bits, total).unwrap() {
            StaticDataB::PartB(b) => assert_eq!(b.ship_type, ship_type(70)),
            other => panic!("expected PartB, got {other:?}"),
        }
    }

    #[test]
    fn dispatcher_surfaces_reserved_part_number() {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, 42);
        w.u(2, 2); // reserved
                   // Pad the remaining 128 bits in two 64-bit writes — BitWriter
                   // can't shift a u64 by 127 in a single u(128, ...) call.
        w.u(64, 0);
        w.u(64, 0);
        let (bits, total) = w.finish();
        match decode_static_data_b(&bits, total).unwrap() {
            StaticDataB::Reserved { mmsi, part_number } => {
                assert_eq!(mmsi, 42);
                assert_eq!(part_number, 2);
            }
            other => panic!("expected Reserved, got {other:?}"),
        }
    }

    #[test]
    fn part_a_all_padding_name_is_not_available() {
        let (bits, total) = build_part_a(1, b"");
        let msg = decode_static_data_b_24a(&bits, total).unwrap();
        assert_eq!(msg.vessel_name, FieldState::NotAvailable);
    }

    #[test]
    fn payload_below_the_dispatcher_floor_fails() {
        // 100 bits is below the spec-canonical Part A floor of 160.
        let (bits, total) = payload_of_type(24, 100);
        assert_eq!(
            decode_static_data_b(&bits, total),
            Err(AisError::PayloadBelowFloor {
                msg_type: 24,
                floor_bits: 160,
                total_bits: 100,
            })
        );
    }

    /// Regression: real-world Type 24 Part A sentences are 27 chars × 6
    /// bits = 162 gross bits, minus 2 fill bits = **160 bits exact**.
    /// That matches ITU-R M.1371-6 §A7-3.22, Table 76 (40-bit header +
    /// 120-bit name). v0.1.0 enforced 168 as the floor for both parts and
    /// rejected every Part A frame with `PayloadTooShort`. Reported by
    /// a Python-bindings consumer with a batch of 161 sentences. The
    /// sentence here is not of that batch: it is a recorded sentence
    /// of gpsd `test/sample.aivdm` (BSD-2-Clause), the first of its
    /// Type 24 pair.
    #[test]
    fn part_a_at_spec_canonical_160_bits_decodes() {
        let (bits, total_bits) = sentence_bits(b"!AIVDM,1,1,,A,H42O55i18tMET00000000000000,2*6D");
        assert_eq!(total_bits, 160, "real-world Part A is 160 bits exactly");
        // Direct decoder works.
        let direct = decode_static_data_b_24a(&bits, total_bits)
            .expect("Part A decode at 160 bits must succeed");
        // Dispatcher routes to PartA.
        match decode_static_data_b(&bits, total_bits)
            .expect("dispatcher must accept 160-bit Part A")
        {
            StaticDataB::PartA(via_dispatcher) => {
                assert_eq!(via_dispatcher, direct, "dispatcher and direct must agree");
                assert_ne!(direct.mmsi, 0, "real payload has a non-zero MMSI");
                assert!(
                    matches!(direct.vessel_name, FieldState::Value(_)),
                    "name field decodes"
                );
            }
            other => panic!("expected PartA, got {other:?}"),
        }
    }

    /// 160-bit input declaring part-number = 1 (Part B). The dispatcher
    /// passes its own 160-bit floor, peeks part=1, dispatches to the
    /// Part B decoder, which fails it on its higher 168-bit floor. One
    /// bit shorter, the dispatcher fails it on its own floor before it
    /// reads the part number, so the failure names 160.
    #[test]
    fn part_b_below_168_bits_fails_in_the_part_b_decoder() {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, 1);
        w.u(2, 1); // part B
        w.u(64, 0); // 64
        w.u(56, 0); // +56 = 120 bits of zero name field
        let (bits, total) = w.finish();
        assert_eq!(total, 160);
        assert_eq!(
            decode_static_data_b(&bits, total),
            Err(AisError::PayloadBelowFloor {
                msg_type: 24,
                floor_bits: 168,
                total_bits: 160,
            })
        );
        assert_eq!(
            decode_static_data_b(&bits, total - 1),
            Err(AisError::PayloadBelowFloor {
                msg_type: 24,
                floor_bits: 160,
                total_bits: 159,
            })
        );
    }

    #[test]
    fn longer_part_a_payload_decodes_to_the_body_of_its_first_bits() {
        // 168 bits, the longest Part A that gpsd takes. The name fills
        // its 20 characters and the tail is ones: a read that ran into
        // the tail would show.
        let (mut bits, total) = build_part_a(42, b"ABCDEFGHIJKLMNOPQRST");
        assert_eq!(total, STATIC_DATA_B_24A_BITS);
        let at_the_floor = decode_static_data_b_24a(&bits, total).unwrap();
        bits.push(0xFF); // 8 bits past the layout
        let longer = decode_static_data_b_24a(&bits, total + 8).unwrap();
        assert_eq!(longer, at_the_floor);
        assert_eq!(longer.vessel_name, text("ABCDEFGHIJKLMNOPQRST"));
        // The dispatcher has a floor check of its own.
        assert_eq!(
            decode_static_data_b(&bits, total + 8),
            Ok(StaticDataB::PartA(at_the_floor))
        );
    }

    #[test]
    fn longer_part_b_payload_decodes_to_the_body_of_its_first_bits() {
        // The VDES capabilities end in a zero bit and the tail is ones:
        // a read that ran into the tail would show.
        let (mut bits, total) = build_part_b(&Fields {
            vdes: 2,
            ..Fields::default()
        });
        assert_eq!(total, STATIC_DATA_B_24B_BITS);
        let at_the_floor = decode_static_data_b_24b(&bits, total).unwrap();
        bits.push(0xFF); // 8 bits past the layout
        let longer = decode_static_data_b_24b(&bits, total + 8).unwrap();
        assert_eq!(longer, at_the_floor);
        assert_eq!(longer.vdes_capabilities, VdesCapabilities::AsmVdeTer);
        // The dispatcher has a floor check of its own.
        assert_eq!(
            decode_static_data_b(&bits, total + 8),
            Ok(StaticDataB::PartB(at_the_floor))
        );
    }

    // -----------------------------------------------------------------
    // Error: payload of another message type, or of the other part
    // -----------------------------------------------------------------

    #[test]
    fn payload_of_another_message_type_fails_in_all_three_decoders() {
        // At the Part B floor, and at 8 bits where the payload is below
        // the floor as well. The part number of these payloads is 0, which
        // the Part B decoder does not take either.
        for got in [18u8, 5] {
            for total_bits in [STATIC_DATA_B_24B_BITS, 8] {
                let (bits, total) = payload_of_type(got, total_bits);
                let wrong_type = AisError::WrongMessageType { got };
                assert_eq!(decode_static_data_b(&bits, total), Err(wrong_type.clone()));
                assert_eq!(
                    decode_static_data_b_24a(&bits, total),
                    Err(wrong_type.clone())
                );
                assert_eq!(decode_static_data_b_24b(&bits, total), Err(wrong_type));
            }
        }
    }

    #[test]
    fn part_a_decoder_fails_a_part_a_below_its_floor() {
        // Called directly: through `decode_static_data_b` the
        // dispatcher's own floor fails the payload first.
        let (bits, _) = build_part_a(1, b"PART A NAME");
        assert_eq!(
            decode_static_data_b_24a(&bits, STATIC_DATA_B_24A_BITS - 1),
            Err(AisError::PayloadBelowFloor {
                msg_type: 24,
                floor_bits: 160,
                total_bits: 159,
            })
        );
    }

    #[test]
    fn dispatcher_fails_a_reserved_part_number_below_its_floor() {
        // Only a reserved part number decodes without the dispatcher's
        // own floor: a Part A or a Part B below 160 bits fails in a
        // part decoder as well, a Part B against 168.
        for part_number in [2u8, 3] {
            let mut w = BitWriter::new();
            w.u(6, 24);
            w.u(2, 0);
            w.u(30, 42);
            w.u(2, u64::from(part_number));
            w.u(64, 0);
            w.u(56, 0);
            let (bits, total) = w.finish();
            assert_eq!(total, STATIC_DATA_B_24A_BITS);

            assert_eq!(
                decode_static_data_b(&bits, total - 1),
                Err(AisError::PayloadBelowFloor {
                    msg_type: 24,
                    floor_bits: 160,
                    total_bits: 159,
                })
            );
            assert_eq!(
                decode_static_data_b(&bits, total),
                Ok(StaticDataB::Reserved {
                    mmsi: 42,
                    part_number
                })
            );
        }
    }

    #[test]
    fn part_a_decoder_fails_a_part_b_payload() {
        let (bits, total) = build_part_b(&Fields::default());
        assert_eq!(
            decode_static_data_b_24a(&bits, total),
            Err(AisError::WrongPartNumber { got: 1 })
        );
    }

    #[test]
    fn part_b_decoder_fails_a_part_a_payload() {
        // The 160 bits of a Part A are below the Part B floor as well.
        let (bits, total) = build_part_a(1, b"PART A NAME");
        assert_eq!(total, STATIC_DATA_B_24A_BITS);
        assert_eq!(
            decode_static_data_b_24b(&bits, total),
            Err(AisError::WrongPartNumber { got: 0 })
        );

        // A Part A of 168 bits is at the Part B floor.
        let mut padded = bits;
        padded.push(0);
        assert_eq!(
            decode_static_data_b_24b(&padded, STATIC_DATA_B_24B_BITS),
            Err(AisError::WrongPartNumber { got: 0 })
        );
    }

    #[test]
    fn part_decoders_fail_a_reserved_part_number() {
        for got in [2u8, 3] {
            let mut w = BitWriter::new();
            w.u(6, 24);
            w.u(2, 0);
            w.u(30, 42);
            w.u(2, u64::from(got));
            w.u(64, 0);
            w.u(64, 0);
            let (bits, total) = w.finish();
            assert_eq!(
                decode_static_data_b_24a(&bits, total),
                Err(AisError::WrongPartNumber { got })
            );
            assert_eq!(
                decode_static_data_b_24b(&bits, total),
                Err(AisError::WrongPartNumber { got })
            );
        }
    }

    #[test]
    fn payload_too_short_to_hold_the_part_number_is_below_the_floor() {
        // A Type 24 that declares Part B, cut one bit into its part
        // number and then just after it. Read past the end, the part
        // number would come out as one nobody sent, so the payload
        // fails on its length, against the floor of the decoder called.
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, 42);
        w.u(2, 1);
        let (bits, total) = w.finish();
        assert_eq!(total, 40);

        // From the 6 bits that hold the message type to the 39 that
        // end inside the part number.
        for total_bits in [6, 39] {
            assert_eq!(
                decode_static_data_b_24a(&bits, total_bits),
                Err(AisError::PayloadBelowFloor {
                    msg_type: 24,
                    floor_bits: 160,
                    total_bits,
                }),
                "{total_bits} bits"
            );
            assert_eq!(
                decode_static_data_b_24b(&bits, total_bits),
                Err(AisError::PayloadBelowFloor {
                    msg_type: 24,
                    floor_bits: 168,
                    total_bits,
                }),
                "{total_bits} bits"
            );
        }
        // Five bits do not hold the message type either.
        assert_eq!(
            decode_static_data_b_24a(&bits, 5),
            Err(AisError::PayloadTooShort)
        );
        assert_eq!(
            decode_static_data_b_24b(&bits, 5),
            Err(AisError::PayloadTooShort)
        );
        assert_eq!(
            decode_static_data_b_24a(&bits, 40),
            Err(AisError::WrongPartNumber { got: 1 })
        );
        // The part is the decoder's own, so the floor is what fails.
        assert_eq!(
            decode_static_data_b_24b(&bits, 40),
            Err(AisError::PayloadBelowFloor {
                msg_type: 24,
                floor_bits: 168,
                total_bits: 40,
            })
        );
    }
}
