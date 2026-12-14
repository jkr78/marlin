//! Caller-chosen decode options: the payload length policy.
//!
//! Each typed message has a layout of `floor..=ceiling` bits
//! (ADR-0035). [`AisDecodeOptions`] tells
//! [`decode_message_with`](crate::decode_message_with) what to do with
//! a payload outside that range, and every decoded
//! [`AisMessage`](crate::AisMessage) reports what the decoder did in
//! [`AisMessage::corrections`](crate::AisMessage::corrections).

/// What a decoder does with a payload shorter than its type's floor.
///
/// `#[non_exhaustive]` so new policies can be added in minor versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ShortPayload {
    /// Fail the message with
    /// [`AisError::PayloadBelowFloor`](crate::AisError::PayloadBelowFloor).
    /// The default.
    #[default]
    Reject,
    /// Append zero bits up to the floor and decode, when at most
    /// `max_bits` bits are missing. A payload that is shorter still, or
    /// too short to hold the message type, repeat indicator and MMSI
    /// (and the part number of a Type 24), fails with
    /// [`AisError::PayloadBelowFloor`](crate::AisError::PayloadBelowFloor).
    /// The message reports
    /// [`AisCorrection::PaddedShort`](crate::AisCorrection::PaddedShort).
    ///
    /// The appended bits read as zeros, as a past-end read does
    /// (ADR-0007): a field that lies in them decodes from zeros. A
    /// `max_bits` of 6, one armor character, covers a sentence that lost
    /// its last payload character.
    Pad {
        /// The most bits the decoder may append.
        max_bits: usize,
    },
}

/// What a decoder does with a payload longer than its type's ceiling.
///
/// `#[non_exhaustive]` so new policies can be added in minor versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum LongPayload {
    /// Decode the message and ignore the bits past the ceiling. The
    /// message reports
    /// [`AisCorrection::IgnoredTrailing`](crate::AisCorrection::IgnoredTrailing).
    /// The default.
    #[default]
    Accept,
    /// Fail the message with
    /// [`AisError::PayloadAboveCeiling`](crate::AisError::PayloadAboveCeiling).
    Reject,
}

/// Runtime configuration for
/// [`decode_message_with`](crate::decode_message_with),
/// [`decode_with`](crate::decode_with) and
/// [`AisFragmentParser`](crate::AisFragmentParser).
///
/// The default keeps the strict floor and the lenient ceiling: a payload
/// below its type's floor fails, and a payload above its ceiling decodes
/// with the trailing bits ignored. Construct with [`Default`] and chain
/// the builder methods:
///
/// ```
/// use marlin_ais::{AisDecodeOptions, LongPayload, ShortPayload};
///
/// let options = AisDecodeOptions::default()
///     .with_short_payload(ShortPayload::Pad { max_bits: 6 })
///     .with_long_payload(LongPayload::Reject);
/// ```
///
/// `#[non_exhaustive]` so new options can be added in minor versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct AisDecodeOptions {
    /// The policy for a payload below its type's floor.
    pub short_payload: ShortPayload,
    /// The policy for a payload above its type's ceiling.
    pub long_payload: LongPayload,
}

impl AisDecodeOptions {
    /// Set the policy for a payload below its type's floor.
    #[must_use]
    pub const fn with_short_payload(mut self, policy: ShortPayload) -> Self {
        self.short_payload = policy;
        self
    }

    /// Set the policy for a payload above its type's ceiling.
    #[must_use]
    pub const fn with_long_payload(mut self, policy: LongPayload) -> Self {
        self.long_payload = policy;
        self
    }
}

/// A change the decoder made to a payload's length so that its layout
/// fits, reported on
/// [`AisMessage::corrections`](crate::AisMessage::corrections).
///
/// The decoder reports a correction under every policy, the default
/// included, so a caller can count or drop the messages that needed one.
/// `#[non_exhaustive]` so new corrections can be added in minor versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AisCorrection {
    /// The payload was below its type's floor, and the decoder appended
    /// `floor_bits - total_bits` zero bits under
    /// [`ShortPayload::Pad`](crate::ShortPayload::Pad).
    PaddedShort {
        /// The floor of the message type: the bit count decoded.
        floor_bits: usize,
        /// The bit count of the payload as received.
        total_bits: usize,
    },
    /// The payload was above its type's ceiling, and the decoder ignored
    /// the last `total_bits - ceiling_bits` bits under
    /// [`LongPayload::Accept`](crate::LongPayload::Accept).
    IgnoredTrailing {
        /// The ceiling of the message type: the last bit the layout
        /// defines.
        ceiling_bits: usize,
        /// The bit count of the payload as received.
        total_bits: usize,
    },
}
