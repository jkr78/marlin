//! Decode error type.

use alloc::string::String;

/// Errors that can occur while decoding a typed NMEA sentence.
///
/// A decode fails only for a structural reason: the sentence is not of
/// the sentence type its decoder takes, or it has fewer fields than the
/// decoder's floor. A sentence with both faults reports the sentence
/// type. A field's value never fails the sentence; an empty field
/// decodes to
/// [`FieldState::NotAvailable`](crate::FieldState::NotAvailable)
/// and a field the decoder cannot give a meaning decodes to
/// [`FieldState::Invalid`](crate::FieldState::Invalid). No 0183 field is
/// mandatory, so a sentence with every field empty is well formed, and
/// fields past the newest known version are ignored. `decode` on a
/// known sentence type with enough fields never returns `Err`.
///
/// `#[non_exhaustive]` so new variants can be added in minor versions
/// without a breaking change. Consumers must include a wildcard arm.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Nmea0183DecodeError {
    /// The sentence had fewer fields than the decoder requires.
    #[error("expected at least {expected} fields, got {got}")]
    #[non_exhaustive]
    NotEnoughFields {
        /// Minimum field count the decoder needed.
        expected: usize,
        /// Number of fields actually present.
        got: usize,
    },

    /// The sentence is not of the sentence type the decoder takes.
    ///
    /// A sentence decoder such as [`decode_gga`](crate::decode_gga)
    /// compares
    /// [`sentence_type`](marlin_nmea_envelope::RawSentence::sentence_type)
    /// with its own, as [`decode`](crate::decode) does to pick a decoder:
    /// the letters are compared as sent, and the talker and the start
    /// delimiter are not read. `decode` never returns this.
    #[error("expected sentence type {expected}, got {got}")]
    #[non_exhaustive]
    WrongSentenceType {
        /// The sentence type the decoder takes.
        expected: &'static str,
        /// The sentence type of the sentence.
        got: String,
    },
}
