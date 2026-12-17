//! # marlin-nmea-0183
//!
//! Sans-I/O typed decoders for NMEA 0183 sentences. Built on
//! [`marlin-nmea-envelope`](marlin_nmea_envelope).
//!
//! The envelope crate produces [`RawSentence`] values — verified framing,
//! the checksum checked as the source's checksum policy asks, fields
//! split as byte slices. This crate turns those into typed Rust structs:
//!
//! ```text
//!  bytes → marlin_nmea_envelope → RawSentence → marlin_nmea_0183 → Nmea0183Message
//! ```
//!
//! # Supported sentence types
//!
//! - **`$__GGA`** — [`GgaData`] — position + fix quality + satellites
//! - **`$__GLL`** — [`GllData`] — position + UTC time + validity status
//! - **`$__HDG`** — [`HdgData`] — magnetic heading, deviation, variation
//! - **`$__HDT`** — [`HdtData`] — true heading
//! - **`$__RMC`** — [`RmcData`] — recommended minimum: time, date,
//!   position, speed, course, magnetic variation
//! - **`$__TLL`** — [`TllData`] — radar/ARPA target position
//! - **`$__TTM`** — [`TtmData`] — radar/ARPA tracked target
//! - **`$__VTG`** — [`VtgData`] — course & speed over ground
//! - **`$PSXN`** — [`PsxnData`] — Kongsberg-family proprietary motion; the
//!   data fields' meanings are install-configurable via [`PsxnLayout`] /
//!   [`DecodeOptions`]
//! - **`$PRDID`** — [`PrdidData`] — proprietary attitude with multiple
//!   vendor dialects; default refuses to guess (emits
//!   [`PrdidData::Raw`]). Select a dialect via
//!   [`DecodeOptions::with_prdid_dialect`].
//!
//! The talker is preserved as metadata on each typed struct rather
//! than dispatched on; `$GPGGA`, `$INGGA`, `$GNGGA` all decode to
//! [`GgaData`] with different `talker` values.
//!
//! # Quickstart
//!
//! ```
//! use marlin_nmea_0183::{FieldState, Nmea0183Message, Nmea0183Parser, Streaming};
//!
//! // Classic NMEA 0183 GGA example (checksum 0x47 = XOR of body bytes).
//! let mut parser = Nmea0183Parser::new(Streaming::new());
//! parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n");
//!
//! match parser.next_message().unwrap().unwrap() {
//!     Nmea0183Message::Gga(gga) => {
//!         assert_eq!(gga.talker, Some(*b"GP"));
//!         assert_eq!(gga.satellites_used, FieldState::Value(8));
//!         assert_eq!(gga.dgps_age_s, FieldState::NotAvailable);
//!     }
//!     _ => panic!("expected GGA"),
//! }
//! ```
//!
//! [`Streaming`] and [`OneShot`] are the two source modes. To choose
//! one at runtime, wrap [`Parser`], the envelope's source-mode enum.
//! [`Nmea0183Parser::with_options`] takes the [`DecodeOptions`] for
//! the strict-by-default decoding of the proprietary sentences (PSXN
//! layout, PRDID dialect).
//!
//! # Envelope types
//!
//! The envelope types a caller handles are re-exported, so a crate that
//! depends on `marlin-nmea-0183` alone can name them: the sentence
//! sources and the [`SentenceSource`] and [`LineSource`] traits that
//! generic code bounds on, the [`ChecksumPolicy`] a source is built with,
//! [`RawSentence`] with its [`TagBlocks`], the [`Grouping`] and the
//! [`EnvelopeGroupError`] of their `grouping`, and [`EnvelopeError`],
//! which [`Nmea0183Error::Envelope`] carries.
//!
//! ```
//! use marlin_nmea_0183::{
//!     ChecksumPolicy, EnvelopeError, EnvelopeGroupError, Grouping, LineSource, Nmea0183Error,
//!     Nmea0183Message, Nmea0183Parser, OneShot, SentenceSource, TagBlocks,
//! };
//!
//! // `SentenceSource` and `LineSource` are imported above only to show
//! // the re-exports: they are the traits that generic code bounds on,
//! // and a concrete source is fed and pulled with its own methods. The
//! // sentence a source yields has the TAG blocks that preceded it.
//! let mut source = OneShot::new();
//! source.feed(b"\\s:r003669959,c:1577836800*70\\$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47");
//! let sentence = source.next_sentence().unwrap().unwrap();
//! let tag_blocks: TagBlocks<'_> = sentence.tag_blocks;
//! assert_eq!(tag_blocks.source(), Some(b"r003669959".as_slice()));
//!
//! // The line has no `g:` field, so it belongs to no TAG block group.
//! let grouping: Result<Option<Grouping>, EnvelopeGroupError> = tag_blocks.grouping();
//! assert_eq!(grouping, Ok(None));
//!
//! // A frame cut before its checksum reaches the caller as an envelope
//! // error.
//! let mut parser = Nmea0183Parser::new(OneShot::new());
//! parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08");
//! assert!(matches!(
//!     parser.next_message(),
//!     Some(Err(Nmea0183Error::Envelope(EnvelopeError::MissingChecksumDelimiter)))
//! ));
//!
//! // The checksum policy is the source's: this crate has none of its
//! // own. A source whose checksum policy is `Optional` yields a
//! // sentence that was sent with no checksum, and the parser decodes
//! // it.
//! let source = OneShot::new().with_checksum_policy(ChecksumPolicy::Optional);
//! let mut parser = Nmea0183Parser::new(source);
//! parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,");
//! assert!(matches!(
//!     parser.next_message(),
//!     Some(Ok(Nmea0183Message::Gga(_)))
//! ));
//! ```
//!
//! # TAG block groups
//!
//! [`Nmea0183Parser`] pulls sentences and yields a typed message with
//! no TAG block; only [`Nmea0183Message::Unknown`] carries the
//! [`RawSentence`], and with it the TAG blocks. A caller that wants the
//! TAG blocks of a sentence, or those of its TAG block group on a feed
//! that links lines with `g:`, pulls lines from a source, feeds a
//! [`TagBlockGroupAssembler`] and decodes each sentence itself. A
//! sentence needs no reassembly, so the loop is short:
//!
//! ```
//! use marlin_nmea_0183::{
//!     decode_with, DecodeOptions, Grouped, Line, Nmea0183Message, Streaming,
//!     TagBlockGroupAssembler,
//! };
//!
//! let options = DecodeOptions::default();
//! let mut source = Streaming::new();
//! let mut assembler = TagBlockGroupAssembler::new();
//! // A group: `s:` and `c:` on a line of their own, then the sentence.
//! source.feed(b"\\g:1-2-7,s:r1,c:1577836800*3B\\\r\n");
//! source.feed(b"\\g:2-2-7*6A\\$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n");
//! // A sentence in no group, with a TAG block of its own.
//! source.feed(b"\\s:r003669959,c:1577836800*70\\$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n");
//!
//! // The talker of each fix, with the source that its TAG blocks give.
//! let mut fixes = Vec::new();
//! while let Some(line) = source.next_line() {
//!     let Ok(line) = line else { continue };
//!     match assembler.feed(&line) {
//!         // No `g:` field: a sentence reads its own TAG blocks.
//!         Ok(Grouped::NotGrouped) => {
//!             if let Line::Sentence(sentence) = &line {
//!                 if let Ok(Nmea0183Message::Gga(gga)) = decode_with(sentence, &options) {
//!                     fixes.push((gga.talker, sentence.tag_blocks.source().map(<[u8]>::to_vec)));
//!                 }
//!             }
//!         }
//!         // Held until the rest of its group arrives.
//!         Ok(Grouped::Held) => {}
//!         // Every sentence of the group reads the TAG blocks of the
//!         // whole group.
//!         Ok(Grouped::Complete(group)) => {
//!             for member in group.lines() {
//!                 let Line::Sentence(sentence) = member else { continue };
//!                 if let Ok(Nmea0183Message::Gga(gga)) = decode_with(&sentence, &options) {
//!                     fixes.push((gga.talker, group.source().map(<[u8]>::to_vec)));
//!                 }
//!             }
//!         }
//!         // The line claims a group it cannot join.
//!         Err(_) => {}
//!     }
//!     // A fed line can discard an open group, and the discard record
//!     // holds the lines of that group. Drain after every feed.
//!     while assembler.take_discard().is_some() {}
//! }
//!
//! assert_eq!(
//!     fixes,
//!     [
//!         (Some(*b"GP"), Some(b"r1".to_vec())),
//!         (Some(*b"GP"), Some(b"r003669959".to_vec())),
//!     ]
//! );
//! ```
//!
//! The rustdoc of [`TagBlockGroupAssembler`] has the rules of a group,
//! its errors and its discard records.
//!
//! # Extension
//!
//! Each sentence type has a **public** sentence decoder
//! ([`decode_gga`], [`decode_hdt`], …). Downstream crates that need
//! proprietary sentences this crate doesn't decode can build their own
//! enum and delegate to these decoders. A sentence decoder takes a
//! sentence of its own sentence type and no other: another is
//! [`Nmea0183DecodeError::WrongSentenceType`]. See the crate
//! [README](https://github.com/jkr78/marlin/blob/main/crates/marlin-nmea-0183/README.md)
//! for a full example.
//!
//! # Policy
//!
//! Unknown sentence types are returned as
//! [`Nmea0183Message::Unknown`] with the raw sentence preserved. They
//! are **not** silently dropped and **not** returned as errors — the
//! caller decides what to do with them.
//!
//! Every decoded field the wire can leave empty, or fill with text the
//! decoder cannot read, is a [`FieldState`]: an empty field is
//! [`FieldState::NotAvailable`], unreadable text is
//! [`FieldState::Invalid`], and a field's value never fails the
//! sentence. [`decode`] fails only for a sentence below its field floor;
//! a sentence decoder called directly fails for a sentence of another
//! sentence type too. The type comes from the `marlin-field` crate and is
//! re-exported here with [`Invalid`], [`Kind`] and [`RawCode`].

#![no_std]

extern crate alloc;

mod error;
mod message;
mod parser;
mod sentences;
mod util;

#[cfg(test)]
pub(crate) mod testing;

pub use error::Nmea0183DecodeError;
pub use message::Nmea0183Message;
pub use parser::{Nmea0183Error, Nmea0183Parser};
pub use sentences::{
    decode_gga, decode_gll, decode_hdg, decode_hdt, decode_prdid, decode_prdid_pitch_roll_heading,
    decode_prdid_roll_pitch_heading, decode_psxn, decode_rmc, decode_tll, decode_ttm, decode_vtg,
    AcquisitionType, AngleReference, DataStatus, DistanceUnits, GgaData, GgaFixQuality, GllData,
    HdgData, HdtData, ParsePsxnLayoutError, ParseUtcDateError, ParseUtcTimeError, PrdidData,
    PrdidDialect, PrdidPitchRollHeading, PrdidRollPitchHeading, PsxnData, PsxnLayout, PsxnSlot,
    RmcData, RmcNavStatus, TargetStatus, TllData, TtmData, UtcDate, UtcTime, VtgData, VtgMode,
};

// The field-state type every decoded field carries, re-exported so a
// caller needs no direct dependency on `marlin-field`.
pub use marlin_field::{FieldState, Invalid, Kind, RawCode};

// Re-export the envelope types a caller needs alongside this crate:
// the sentence sources `Nmea0183Parser` wraps (`Parser` for a source
// mode chosen at runtime), the `ChecksumPolicy` a source is built with,
// the traits that generic code bounds on,
// `RawSentence` for pattern-matching `Nmea0183Message::Unknown` with the
// types of its `tag_blocks`, `Grouping` and `EnvelopeGroupError` for
// their `grouping`, `Line` for the `next_line` of the sources, the
// TAG block group assembler with what it returns, and the
// error `Nmea0183Error::Envelope` carries.
pub use marlin_nmea_envelope::{
    ChecksumPolicy, DiscardedGroup, EnvelopeError, EnvelopeGroupError, GroupDiscardCause, Grouped,
    Grouping, Line, LineSource, OneShot, Parser, RawSentence, SentenceSource, Streaming, TagBlock,
    TagBlockGroup, TagBlockGroupAssembler, TagBlocks,
};

use marlin_nmea_envelope::RawSentence as Raw;

/// Decode a [`RawSentence`] into a typed [`Nmea0183Message`] using the
/// default [`DecodeOptions`].
///
/// Dispatch is on
/// [`sentence_type`](marlin_nmea_envelope::RawSentence::sentence_type)
/// alone — the talker is preserved on each typed struct but not used
/// for routing. `$GPGGA`, `$INGGA`, `$GNGGA` all land in
/// [`Nmea0183Message::Gga`] with distinct `talker` values.
///
/// Equivalent to `decode_with(raw, &DecodeOptions::default())`. Use
/// [`decode_with`] when you need to configure ambiguous decodings such
/// as the PSXN layout.
///
/// Sentence types this crate doesn't recognize return
/// [`Nmea0183Message::Unknown`] wrapping a clone of the input, so the
/// caller can decode them with their own logic or discard them.
///
/// # Errors
///
/// Returns [`Nmea0183DecodeError::NotEnoughFields`] when a sentence of a
/// **recognized** type has fewer fields than the decoder's floor. A
/// field's value never fails the sentence: it decodes to a
/// [`FieldState`]. Unknown types are **not** errors — see above.
pub fn decode<'a>(raw: &Raw<'a>) -> Result<Nmea0183Message<'a>, Nmea0183DecodeError> {
    decode_with(raw, &DecodeOptions::default())
}

/// Decode a [`RawSentence`] into a typed [`Nmea0183Message`] using the
/// supplied [`DecodeOptions`].
///
/// The options carry per-sentence knobs for decodings that can't be
/// inferred from the bytes alone — currently the [`PsxnLayout`].
///
/// # Errors
///
/// Returns [`Nmea0183DecodeError::NotEnoughFields`] from the sentence
/// decoder, the only error of a decode that picks its decoder by the
/// sentence type. Unknown sentence types are **not** errors — they
/// return [`Nmea0183Message::Unknown`] wrapping the input.
pub fn decode_with<'a>(
    raw: &Raw<'a>,
    options: &DecodeOptions,
) -> Result<Nmea0183Message<'a>, Nmea0183DecodeError> {
    match raw.sentence_type {
        "GGA" => Ok(Nmea0183Message::Gga(decode_gga(raw)?)),
        "GLL" => Ok(Nmea0183Message::Gll(decode_gll(raw)?)),
        "HDT" => Ok(Nmea0183Message::Hdt(decode_hdt(raw)?)),
        "RMC" => Ok(Nmea0183Message::Rmc(decode_rmc(raw)?)),
        "VTG" => Ok(Nmea0183Message::Vtg(decode_vtg(raw)?)),
        "HDG" => Ok(Nmea0183Message::Hdg(decode_hdg(raw)?)),
        "TTM" => Ok(Nmea0183Message::Ttm(decode_ttm(raw)?)),
        "TLL" => Ok(Nmea0183Message::Tll(decode_tll(raw)?)),
        "PSXN" => Ok(Nmea0183Message::Psxn(decode_psxn(
            raw,
            &options.psxn_layout,
        )?)),
        "PRDID" => Ok(Nmea0183Message::Prdid(decode_prdid(
            raw,
            options.prdid_dialect,
        )?)),
        _ => Ok(Nmea0183Message::Unknown(raw.clone())),
    }
}

/// Runtime configuration for ambiguous sentence decodings.
///
/// Several NMEA sentence types cannot be interpreted correctly from
/// bytes alone — their schema depends on vendor or install-time
/// configuration. `DecodeOptions` carries the knobs needed to resolve
/// that ambiguity.
///
/// Construct with [`Default`] and chain builder methods:
///
/// ```
/// use marlin_nmea_0183::{DecodeOptions, PsxnLayout};
///
/// let opts = DecodeOptions::default()
///     .with_psxn_layout("rphx1".parse::<PsxnLayout>().unwrap());
/// ```
///
/// `#[non_exhaustive]` so that an option can be added in a minor
/// version without a breaking change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DecodeOptions {
    /// Layout used when decoding `$PSXN` sentences. See [`PsxnLayout`]
    /// for the full configuration surface.
    pub psxn_layout: PsxnLayout,
    /// Dialect used when decoding `$PRDID` sentences. Default
    /// [`PrdidDialect::Unknown`] refuses to guess and emits
    /// [`PrdidData::Raw`].
    pub prdid_dialect: PrdidDialect,
}

impl DecodeOptions {
    /// Set the PSXN layout.
    #[must_use]
    pub fn with_psxn_layout(mut self, layout: PsxnLayout) -> Self {
        self.psxn_layout = layout;
        self
    }

    /// Set the PRDID dialect.
    #[must_use]
    pub fn with_prdid_dialect(mut self, dialect: PrdidDialect) -> Self {
        self.prdid_dialect = dialect;
        self
    }
}
