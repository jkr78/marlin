//! # marlin-ais
//!
//! Sans-I/O typed decoders for AIS (AIVDM/AIVDO) messages.
//!
//! Built on [`marlin_nmea_envelope`] for NMEA-0183 framing. This
//! crate adds:
//!
//! - **ASCII armor decode** — each `!AIVDM` payload character
//!   represents 6 bits; [`armor::decode`] unpacks them into a
//!   densely-packed bit stream with fill-bit handling.
//! - **Bit-level reader** — [`BitReader`] extracts unsigned, signed
//!   two's-complement, boolean, and 6-bit-ASCII string fields from the
//!   bit stream.
//! - **AIVDM wrapper parser** — [`parse_aivdm_wrapper`] extracts the
//!   header fields (fragment count, sequential id, channel, payload,
//!   fill bits) from a [`RawSentence`].
//! - **Typed message decoders** — [`decode_message`] and [`decode`]
//!   route on the 6-bit message type to a typed [`AisMessageBody`]
//!   variant: Types 1/2/3 ([`PositionReportA`]), 4 and 11
//!   ([`BaseStationReport`]), 5
//!   ([`StaticAndVoyageA`]), 9 ([`SarAircraftPositionReport`]), 18
//!   ([`PositionReportB`]), 19 ([`ExtendedPositionReportB`]), 21
//!   ([`AidToNavigationReport`]), 27 ([`LongRangePositionReport`]), and
//!   24 Parts A and B
//!   ([`StaticDataB24A`], [`StaticDataB24B`]). Every other type
//!   surfaces as [`AisMessageBody::Other`] with the raw bits. Every
//!   field the wire can put in a non-value state is a [`FieldState`]:
//!   a value, an over-range bound (`AtLeast`), not available, or
//!   invalid with the raw code. A field's value never fails the
//!   message; a decode fails only for framing or a payload length
//!   outside the type's layout. A body decoder called directly, such
//!   as [`decode_position_report_b`], also fails a payload of another
//!   message type.
//! - **Payload length policy** — every typed message type has a layout
//!   of `floor..=ceiling` bits. [`AisDecodeOptions`] chooses whether a
//!   payload below the floor fails or is zero-padded
//!   ([`ShortPayload`]), and whether a payload above the ceiling fails or
//!   decodes with the trailing bits ignored ([`LongPayload`]). The
//!   default fails short payloads and accepts long ones.
//!   [`decode_message_with`], [`decode_with`] and
//!   [`AisFragmentParser::with_options`] take the options, and
//!   [`AisMessage::corrections`] reports each [`AisCorrection`] the
//!   decoder made, under every policy.
//! - **Multi-sentence reassembly** — [`AisReassembler`] joins
//!   fragments keyed on `(channel, sequential_id)`;
//!   [`AisFragmentParser`] runs the whole pipeline from bytes to
//!   [`AisMessage`], or to a [`TaggedAisMessage`]: the message with
//!   the TAG blocks of the lines that carried it, those of its whole
//!   TAG block group when a feed groups its lines with `g:`.
//!
//! # Layered architecture
//!
//! ```text
//!  bytes ─▶ nmea_envelope ─▶ RawSentence ─▶ parse_aivdm_wrapper
//!                                             ↓
//!                                           AisReassembler (multi-sentence only)
//!                                             ↓
//!                                           armor::decode ─▶ (bits, total_bits)
//!                                                              ↓
//!                                                           BitReader ─▶ typed msg
//! ```
//!
//! Each layer is independently useful. Downstream crates that want
//! bit-level access to AIS payloads (e.g. to decode a message type
//! this crate doesn't support) use [`armor::decode`] and [`BitReader`]
//! directly.
//!
//! # Envelope types
//!
//! The envelope types a caller handles are re-exported, so a crate that
//! depends on `marlin-ais` alone can name them: the sentence sources and
//! the [`SentenceSource`] and [`LineSource`] traits that generic code
//! bounds on, the [`ChecksumPolicy`] a source is built with,
//! [`RawSentence`] with its [`TagBlocks`], the [`Grouping`] and the
//! [`EnvelopeGroupError`] of their `grouping`, and [`EnvelopeError`],
//! which [`AisError::Envelope`] carries.
//!
//! ```
//! use marlin_ais::{
//!     AisError, AisFragmentParser, AisMessageBody, ChecksumPolicy, EnvelopeError,
//!     EnvelopeGroupError, Grouping, LineSource, OneShot, SentenceSource, TagBlocks,
//! };
//!
//! // `SentenceSource` and `LineSource` are imported above only to show
//! // the re-exports: they are the traits that generic code bounds on,
//! // and a concrete source is fed and pulled with its own methods. The
//! // sentence a source yields has the TAG blocks that preceded it.
//! let mut source = OneShot::new();
//! source.feed(b"\\s:r003669959,c:1577836800*70\\!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23");
//! let sentence = source.next_sentence().unwrap().unwrap();
//! let tag_blocks: TagBlocks<'_> = sentence.tag_blocks;
//! assert_eq!(tag_blocks.unix_time(), Some(1_577_836_800));
//!
//! // The line has no `g:` field, so it belongs to no TAG block group.
//! let grouping: Result<Option<Grouping>, EnvelopeGroupError> = tag_blocks.grouping();
//! assert_eq!(grouping, Ok(None));
//!
//! // A frame cut before its checksum reaches the caller as an envelope
//! // error.
//! let mut parser = AisFragmentParser::new(OneShot::new());
//! parser.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0");
//! assert!(matches!(
//!     parser.next_message(),
//!     Some(Err(AisError::Envelope(EnvelopeError::MissingChecksumDelimiter)))
//! ));
//!
//! // The checksum policy is the source's: this crate has none of its
//! // own. A source whose checksum policy is `Optional` yields a
//! // sentence that was sent with no checksum, and the parser decodes
//! // it.
//! let source = OneShot::new().with_checksum_policy(ChecksumPolicy::Optional);
//! let mut parser = AisFragmentParser::new(source);
//! parser.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0");
//! let message = parser.next_message().unwrap().unwrap();
//! assert!(matches!(message.body, AisMessageBody::Type1(_)));
//! ```

#![no_std]

extern crate alloc;

mod aid_to_navigation_report;
mod aivdm;
pub mod armor;
mod base_station_report;
mod bit_reader;
mod error;
mod extended_position_report_b;
mod layout;
mod long_range_position_report;
mod message;
mod options;
mod parser;
mod position_report_a;
mod position_report_b;
mod reassembly;
mod sar_aircraft_position_report;
mod shared_types;
mod ship_type;
mod static_data_b;
mod static_voyage_a;

#[cfg(test)]
pub(crate) mod testing;

pub use aid_to_navigation_report::{
    decode_aid_to_navigation_report, AidToNavigationReport, AtonType, AID_TO_NAVIGATION_REPORT_BITS,
};
pub use aivdm::{parse_aivdm_wrapper, AivdmHeader};
pub use base_station_report::{
    decode_base_station_report, BaseStationReport, BASE_STATION_REPORT_BITS,
};
pub use bit_reader::BitReader;
pub use error::AisError;
pub use extended_position_report_b::{
    decode_extended_position_report_b, ExtendedPositionReportB, EXTENDED_POSITION_REPORT_B_BITS,
};
pub use long_range_position_report::{
    decode_long_range_position_report, LongRangePositionReport, LONG_RANGE_POSITION_REPORT_BITS,
};
pub use message::{
    decode, decode_message, decode_message_with, decode_with, AisMessage, AisMessageBody,
};
pub use options::{AisCorrection, AisDecodeOptions, LongPayload, ShortPayload};
pub use parser::{AisFragmentParser, TaggedAisMessage};
pub use position_report_a::{
    decode_position_report_a, ManoeuvreIndicator, NavStatus, PositionReportA, RateOfTurn,
    TurnDirection, POSITION_REPORT_A_BITS,
};
pub use position_report_b::{decode_position_report_b, PositionReportB, POSITION_REPORT_B_BITS};
pub use reassembly::{
    AisReassembler, DiscardCause, DiscardedPartial, ReassembledPayload, DEFAULT_MAX_PARTIALS,
};
pub use sar_aircraft_position_report::{
    decode_sar_aircraft_position_report, AltitudeSensor, SarAircraftPositionReport,
    SAR_AIRCRAFT_POSITION_REPORT_BITS,
};
pub use shared_types::{
    is_auxiliary_craft_mmsi, Dimensions, EpfdType, PositioningStatus, Timestamp, TransmitPower,
};
pub use ship_type::{HazardCategory, ShipCategory, ShipSubtype, ShipType};
pub use static_data_b::{
    decode_static_data_b, decode_static_data_b_24a, decode_static_data_b_24b, ManufacturerId,
    StaticDataB, StaticDataB24A, StaticDataB24B, Type24BExtent, VdesCapabilities,
    STATIC_DATA_B_24A_BITS, STATIC_DATA_B_24B_BITS,
};
pub use static_voyage_a::{
    decode_static_and_voyage_a, AisVersion, Eta, StaticAndVoyageA, STATIC_VOYAGE_A_BITS,
};

// Re-export the field-state type every decoded field is read through, so
// a caller needs no direct dependency on marlin-field.
pub use marlin_field::{FieldState, Invalid, Kind, RawCode};

// Re-export the envelope types a caller needs alongside this crate:
// the sentence sources `AisFragmentParser` wraps (`Parser` for a source
// mode chosen at runtime), the `ChecksumPolicy` a source is built with,
// the traits that generic code bounds on,
// `RawSentence` for the single-fragment `decode` entry point with the
// types of its `tag_blocks`, `Grouping` and `EnvelopeGroupError` for
// their `grouping`, `Line` for the `next_line` of the sources, the
// TAG block group assembler with what it returns, and the
// error `AisError::Envelope` carries.
pub use marlin_nmea_envelope::{
    ChecksumPolicy, DiscardedGroup, EnvelopeError, EnvelopeGroupError, GroupDiscardCause, Grouped,
    Grouping, Line, LineSource, OneShot, Parser, RawSentence, SentenceSource, Streaming, TagBlock,
    TagBlockGroup, TagBlockGroupAssembler, TagBlocks,
};
