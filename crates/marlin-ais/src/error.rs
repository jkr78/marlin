//! AIS error type.

/// Errors that can occur while decoding AIS sentences.
///
/// Every variant is a message failure for a structural reason: the
/// envelope, the AIVDM wrapper, the armor, a payload length outside the
/// message type's layout, or multi-sentence reassembly. A field's value
/// never fails the message: a sentinel, reserved or out-of-range code
/// decodes to the field's [`FieldState`](crate::FieldState), and a field
/// whose bits lie past the payload end is not available. The
/// [`AisDecodeOptions`](crate::AisDecodeOptions) length policy decides
/// whether a payload below the floor or above the ceiling fails; by
/// default trailing bits past the ceiling are ignored. An unknown message
/// type is a raw payload, not an error.
///
/// `#[non_exhaustive]` so new variants can be added in minor versions
/// without a breaking change. Consumers must include a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AisError {
    /// Envelope-level failure (framing, checksum, TAG block, buffer
    /// overflow) forwarded from [`marlin_nmea_envelope::EnvelopeError`].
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
    /// repeat indicator, and from a per-type `decode_*` function called
    /// directly with a payload below its floor. The dispatcher reports a
    /// payload below its type's floor as
    /// [`PayloadBelowFloor`](Self::PayloadBelowFloor) instead.
    #[error("payload too short for the chosen decoder")]
    PayloadTooShort,

    /// The payload length × 6 would overflow `usize`.
    #[error("payload length overflows bit-count arithmetic")]
    PayloadTooLong,

    /// The dispatcher read the message type, and the payload has fewer
    /// bits than the type's floor (e.g. a 162-bit Type 18, floor 168).
    /// Under the default [`ShortPayload::Reject`](crate::ShortPayload::Reject)
    /// every such payload fails;
    /// [`ShortPayload::Pad`](crate::ShortPayload::Pad) fails only one it
    /// cannot pad. A Type 24 names the floor of the part it reached:
    /// Part A's 160 bits before the part number is read, and the part's
    /// own floor after.
    #[error("Type {msg_type} payload has {total_bits} bits, below the {floor_bits}-bit floor")]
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
    // surfaced through `AisFragmentParser::next_message`.
    // -----------------------------------------------------------------
    /// Multi-sentence reassembly received a fragment out of the
    /// expected order (e.g. fragment 3 before fragment 2), or a
    /// continuation fragment with no partial open on its
    /// `(channel, sequential_id)` key. It speaks for that fragment
    /// only; a partial it discards gets a
    /// [`ReassemblyDiscarded`](Self::ReassemblyDiscarded) of its own.
    #[error("multi-sentence reassembly received fragments out of order")]
    ReassemblyOutOfOrder,

    /// The reassembler discarded a partial before it completed. The
    /// record names the cause and how many fragments the partial held.
    /// It never speaks for the fragment being fed, so it is queued and
    /// surfaces on a later poll.
    #[error("multi-sentence reassembly discarded a partial ({0})")]
    ReassemblyDiscarded(crate::DiscardedPartial),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_stays_small() {
        // A discard record rides in every queued error; it must not
        // grow the type every decode returns.
        assert!(core::mem::size_of::<AisError>() <= 8);
    }
}
