//! AIS error type.

/// Errors that can occur while decoding AIS sentences.
///
/// Every variant is a message failure for a structural reason: the
/// envelope, the AIVDM wrapper, the armor, a payload of another message
/// type or part than its body decoder takes, a payload length outside
/// the message type's layout, multi-sentence reassembly, or a TAG block
/// group that
/// [`next_tagged_message`](crate::AisFragmentParser::next_tagged_message)
/// could not use whole. A field's value never fails the message: a
/// sentinel, reserved or out-of-range code decodes to the field's
/// [`FieldState`](crate::FieldState), and a field whose bits lie past the
/// payload end is not available. The
/// [`AisDecodeOptions`](crate::AisDecodeOptions) length policy decides
/// whether a payload below the floor or above the ceiling fails; by
/// default trailing bits past the ceiling are ignored. A message type
/// that [`decode_message`](crate::decode_message) does not decode is a
/// raw payload, not an error.
///
/// A payload given to a body decoder reports the first of three
/// faults: its message type, its part number, its length. One too short
/// to hold the message type or the part number is
/// [`PayloadTooShort`](Self::PayloadTooShort).
///
/// `#[non_exhaustive]` so new variants can be added in minor versions
/// without a breaking change. Consumers must include a wildcard arm.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AisError {
    /// Envelope-level failure (framing, checksum, TAG block, line
    /// length) forwarded from [`marlin_nmea_envelope::EnvelopeError`].
    #[error("envelope error: {0}")]
    Envelope(#[from] marlin_nmea_envelope::EnvelopeError),

    /// The sentence is not an AIS encapsulation sentence — its start
    /// delimiter is not `!` or its sentence type is not `VDM`/`VDO`.
    #[error("not an AIS encapsulation sentence")]
    NotAnAisSentence,

    /// The AIVDM/AIVDO wrapper fields are missing or structurally
    /// malformed (wrong field count, non-numeric fragment-count, etc.).
    #[error("malformed AIVDM/AIVDO wrapper")]
    MalformedWrapper,

    /// A byte in the armored payload is not in the AIS 6-bit armor
    /// alphabet (valid range: `0`–`W` or `` ` ``–`w` in ASCII).
    #[error("invalid armor character {0:#04x}")]
    InvalidArmorChar(u8),

    /// The declared fill-bits count is out of range (must be 0..=5).
    #[error("invalid fill-bits count {0} (must be 0..=5)")]
    InvalidFillBits(u8),

    /// The payload has fewer bits than the operation needs, and no
    /// message type is known to name. Surfaces from `armor::decode` when
    /// the declared fill-bits count exceeds the payload's gross bit
    /// count, from [`decode_message`](crate::decode_message) when the
    /// payload has fewer than the 8 bits of the message type and the
    /// repeat indicator, and from a body decoder called
    /// directly with a payload below its floor. The dispatcher reports a
    /// payload below its type's floor as
    /// [`PayloadBelowFloor`](Self::PayloadBelowFloor) instead.
    #[error("payload too short for the chosen decoder")]
    PayloadTooShort,

    /// The payload length × 6 would overflow `usize`.
    #[error("payload length overflows bit-count arithmetic")]
    PayloadTooLong,

    /// The payload is of a message type the body decoder does not take.
    ///
    /// A body decoder such as
    /// [`decode_position_report_b`](crate::decode_position_report_b)
    /// compares the first six bits of the payload with its own message
    /// type, as [`decode_message`](crate::decode_message) does to pick
    /// a decoder. `decode_message` never returns this: a message type
    /// it does not decode is
    /// [`AisMessageBody::Other`](crate::AisMessageBody::Other).
    ///
    /// The variant does not name the message type the decoder takes.
    /// The caller chose the decoder, and
    /// [`decode_position_report_a`](crate::decode_position_report_a)
    /// takes three.
    #[error("the chosen decoder does not take message type {got}")]
    #[non_exhaustive]
    WrongMessageType {
        /// The message type of the payload.
        got: u8,
    },

    /// The payload is a Type 24 of a part the body decoder does not
    /// take.
    ///
    /// [`decode_static_data_b_24a`](crate::decode_static_data_b_24a)
    /// takes part number 0 and
    /// [`decode_static_data_b_24b`](crate::decode_static_data_b_24b)
    /// part number 1.
    /// [`decode_static_data_b`](crate::decode_static_data_b) takes
    /// every part number and never returns this, nor does
    /// [`decode_message`](crate::decode_message).
    #[error("the chosen decoder does not take part number {got}")]
    #[non_exhaustive]
    WrongPartNumber {
        /// The part number of the payload: 0 for Part A, 1 for Part B,
        /// 2 and 3 reserved.
        got: u8,
    },

    /// The dispatcher read the message type, and the payload has fewer
    /// bits than the type's floor (e.g. a 162-bit Type 18, floor 168).
    /// Under the default [`ShortPayload::Reject`](crate::ShortPayload::Reject)
    /// every such payload fails;
    /// [`ShortPayload::Pad`](crate::ShortPayload::Pad) fails only one it
    /// cannot pad. A Type 24 names the floor of the part it reached:
    /// Part A's 160 bits before the part number is read, and the part's
    /// own floor after.
    #[error("Type {msg_type} payload has {total_bits} bits, below the {floor_bits}-bit floor")]
    #[non_exhaustive]
    PayloadBelowFloor {
        /// The 6-bit message type at the head of the payload.
        msg_type: u8,
        /// The shortest payload the message type's layout decodes.
        floor_bits: u16,
        /// The bit count of the payload, saturated at `u16::MAX`. The
        /// field is narrow so that an error stays small.
        total_bits: u16,
    },

    /// The payload has more bits than the message type's ceiling, and
    /// the caller chose [`LongPayload::Reject`](crate::LongPayload::Reject).
    /// Under the default [`LongPayload::Accept`](crate::LongPayload::Accept)
    /// the message decodes and reports
    /// [`AisCorrection::IgnoredTrailing`](crate::AisCorrection::IgnoredTrailing)
    /// instead.
    #[error("Type {msg_type} payload has {total_bits} bits, above the {ceiling_bits}-bit ceiling")]
    #[non_exhaustive]
    PayloadAboveCeiling {
        /// The 6-bit message type at the head of the payload.
        msg_type: u8,
        /// The longest payload the message type's layout defines.
        ceiling_bits: u16,
        /// The bit count of the payload, saturated at `u16::MAX`. The
        /// field is narrow so that an error stays small.
        total_bits: u16,
    },

    // -----------------------------------------------------------------
    // Multi-sentence reassembly — emitted by `AisReassembler` and
    // surfaced through the two pulls of `AisFragmentParser`.
    // -----------------------------------------------------------------
    /// Multi-sentence reassembly received a fragment out of order: its
    /// number is not the next one of the partial on its
    /// `(channel, sequential_id)` key (e.g. fragment 3 before fragment
    /// 2), its fragment count differs from the partial's, or no partial
    /// is open on the key. A first fragment is never out of order. The
    /// error speaks for the fed fragment only; a partial it discards
    /// gets a [`ReassemblyDiscarded`](Self::ReassemblyDiscarded) of its
    /// own.
    #[error("multi-sentence reassembly received fragments out of order")]
    ReassemblyOutOfOrder,

    /// The reassembler discarded a partial before it completed. The
    /// record names the cause and how many fragments the partial held.
    /// It never speaks for the fragment being fed, so it is queued and
    /// surfaces on a later poll.
    #[error("multi-sentence reassembly discarded a partial ({0})")]
    ReassemblyDiscarded(crate::DiscardedPartial),

    // -----------------------------------------------------------------
    // TAG block groups — emitted by the `TagBlockGroupAssembler` of
    // `AisFragmentParser` and surfaced through `next_tagged_message`
    // alone.
    // -----------------------------------------------------------------
    /// A line cannot join the TAG block group its `g:` field claims:
    /// the field does not read, the line is out of order, or it is a
    /// first line whose total is above the limit. It speaks for that
    /// line only, and the line is not decoded; an open group it
    /// discards gets a [`GroupDiscarded`](Self::GroupDiscarded) of its
    /// own.
    #[error("TAG block group: {0}")]
    Group(#[from] marlin_nmea_envelope::EnvelopeGroupError),

    /// The parser discarded an open TAG block group before it
    /// completed. The record names the cause and the group code and
    /// holds the lines the group had, none of which is decoded. It
    /// never speaks for the line being fed, so it is queued and
    /// surfaces on a later poll.
    ///
    /// The record is boxed: it owns the lines, and unboxed it would
    /// make the error 56 bytes where boxed it is 16.
    #[error(
        "TAG block group {} discarded ({}), lines held: {}",
        .0.code(),
        .0.cause(),
        .0.len()
    )]
    GroupDiscarded(alloc::boxed::Box<marlin_nmea_envelope::DiscardedGroup>),
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn size_stays_small() {
        // A discard record rides in every queued error; it must not
        // grow the type every decode returns. It was 8 bytes until
        // the errors of a TAG block group joined it: the error of a
        // line is 12 with the discriminant, and the record of a
        // discarded group, which owns its lines, is boxed to stay a
        // pointer.
        assert!(core::mem::size_of::<AisError>() <= 16);
    }

    #[test]
    fn wrong_message_type_names_the_message_type_of_the_payload() {
        assert_eq!(
            AisError::WrongMessageType { got: 5 }.to_string(),
            "the chosen decoder does not take message type 5"
        );
    }

    #[test]
    fn wrong_part_number_names_the_part_number_of_the_payload() {
        assert_eq!(
            AisError::WrongPartNumber { got: 1 }.to_string(),
            "the chosen decoder does not take part number 1"
        );
    }
}
