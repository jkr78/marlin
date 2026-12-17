use core::fmt;

use marlin_field::Kind;

/// Errors returned by [`crate::decode`] and [`crate::precision_timestamp_us`].
///
/// A decode fails only for a fault, a structural defect of the input, of
/// four kinds: the framing, the Tag 1 checksum, a Tag 1 or a Tag 2 that
/// occurs more than once, and the mandatory Tag 2 precision timestamp. A
/// field's value never fails the set: a scaled tag carrying the ST 0601
/// sentinel, a known tag with the wrong wire length, or a scaled tag or
/// Tag 65 that occurs more than once decodes to a field state on the
/// [`St0601`](crate::St0601) field. The crate never panics; malformed
/// input always surfaces as one of these.
///
/// The variants are listed in no order. An input with several faults
/// reports one of them, picked by the fault order, which each function
/// states under `# Errors`: [`decode`](crate::decode#errors) and
/// [`precision_timestamp_us`](crate::precision_timestamp_us#errors).
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum KlvDecodeError {
    /// The input ended before the 16-byte key, the octets of the outer
    /// length, or the bytes the outer length declares. More input could
    /// complete the packet; an item that runs past the declared end is
    /// [`ItemOverrun`](Self::ItemOverrun) instead.
    #[error("input truncated: needed {needed} bytes at offset {offset}, had {available}")]
    #[non_exhaustive]
    Truncated {
        /// Byte offset into the input where the missing data was expected.
        offset: usize,
        /// Number of bytes required to satisfy the read.
        needed: usize,
        /// Number of bytes actually available from `offset` to the end of input.
        available: usize,
    },
    /// A BER long-form length claims more length-octets than fit in a `usize` on this
    /// platform, or uses the illegal indefinite-length form (`0x80`).
    #[error("BER length too large for this platform")]
    LengthOverflow,
    /// The input holds bytes after the end the outer length declares: a
    /// second packet, padding, or an outer length that is too small.
    /// [`crate::decode`] takes exactly one packet. A caller that holds
    /// several back to back splits the input with [`crate::packets`] first.
    #[error("{count} bytes after the packet's declared end at offset {offset}")]
    #[non_exhaustive]
    TrailingBytes {
        /// Byte offset of the end the outer length declares, which is the
        /// length of the packet.
        offset: usize,
        /// Number of bytes from `offset` to the end of the input.
        count: usize,
    },
    /// An item's tag, its length octets or its value run past the end the
    /// outer length declares, so the item lengths and the outer length
    /// disagree. The input ends at the declared end, and more input cannot
    /// complete the packet.
    #[error("{}item at offset {offset} runs past the packet's declared end", TagPrefix(*tag))]
    #[non_exhaustive]
    ItemOverrun {
        /// The tag of the item, or `None` when the declared end falls
        /// inside the tag.
        tag: Option<u32>,
        /// Byte offset of the first byte of the item.
        offset: usize,
    },
    /// An item's tag cannot be read as a number this crate holds. Its first
    /// byte is `0x80`, a leading group of zeros that the BER-OID coding
    /// forbids: a tag is encoded in the fewest bytes. Or its number is above
    /// `u32::MAX`.
    #[error("tag at offset {offset} has a leading 0x80 byte or does not fit in 32 bits")]
    #[non_exhaustive]
    BadTag {
        /// Byte offset of the first byte of the tag.
        offset: usize,
    },
    /// The Tag 1 checksum in the final item does not match the BCC computed
    /// over every byte before its value, an earlier Tag 1 included.
    #[error("checksum mismatch: computed {computed:#06x}, embedded {embedded:#06x}")]
    #[non_exhaustive]
    BadChecksum {
        /// Checksum computed over the input bytes.
        computed: u16,
        /// Checksum embedded in the input's Tag 1 item.
        embedded: u16,
    },
    /// The set does not end with a readable Tag 1 checksum: the item is
    /// absent, is not the final item, or its value is not 2 bytes.
    #[error("Tag 1 checksum absent, not the final item, or not 2 bytes")]
    MissingChecksum,
    /// Tag 1 (the checksum) or Tag 2 (the precision timestamp) occurs more
    /// than once in the set; each is single-use. The occurrences are
    /// counted whatever their lengths, so a wrong-length Tag 2 beside a
    /// readable one is this and not [`BadTimestamp`](Self::BadTimestamp).
    #[error("Tag {tag} occurs more than once in the set")]
    #[non_exhaustive]
    RepeatedTag {
        /// The tag that is repeated: 1 or 2.
        tag: u32,
    },
    /// The set carries no readable Tag 2 precision timestamp, the one mandatory
    /// field: the item is absent, or its value is not 8 bytes.
    #[error("Tag 2 precision timestamp absent or not 8 bytes")]
    BadTimestamp,
    /// The first 16 bytes of the input are not the UAS Datalink LS key
    /// ([`crate::UAS_LS_KEY`]).
    #[error("key is not the UAS Datalink Local Set key")]
    BadKey,
}

/// Bytes of a buffer that [`crate::packets`] could not frame as a packet.
///
/// Every variant covers a span of the buffer: `offset` is where the span starts
/// and `count` is its length. The walk goes on after the span, so an error costs
/// only the bytes it covers. [`packets`](crate::packets) states where each span
/// ends.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum KlvSplitError {
    /// The bytes at `offset` do not begin with `06 0E 2B 34`, the four bytes every
    /// key begins with: padding, bytes of another format, or what a wrong outer
    /// length left behind.
    #[error("{count} bytes at offset {offset} do not begin with a key")]
    #[non_exhaustive]
    NotAKey {
        /// Byte offset of the first byte that is not part of a packet.
        offset: usize,
        /// Number of bytes in the span.
        count: usize,
    },
    /// A key begins at `offset`, and the buffer ends inside its 16 bytes, inside
    /// the octets of its outer length, or before the end that length declares.
    /// The packet is cut short, which more input can cure, or its outer length is
    /// wrong. The span runs to the next whole packet, or to the end of the buffer
    /// when there is none. A caller that reads a stream in chunks stops at the
    /// first one and carries its bytes over: [`packets`](crate::packets) has the
    /// rule.
    #[error("packet at offset {offset} runs past the end of the buffer: {count} bytes not framed")]
    #[non_exhaustive]
    Truncated {
        /// Byte offset of the first byte of the key.
        offset: usize,
        /// Number of bytes in the span.
        count: usize,
    },
    /// A key begins at `offset`, and its outer length is the indefinite form
    /// (`0x80`), has more octets than a `usize`, or declares an end past
    /// `usize::MAX`.
    #[error(
        "outer length of the packet at offset {offset} is too large: {count} bytes not framed"
    )]
    #[non_exhaustive]
    LengthOverflow {
        /// Byte offset of the first byte of the key.
        offset: usize,
        /// Number of bytes in the span.
        count: usize,
    },
}

impl KlvSplitError {
    /// Byte offset in the buffer where the span this error covers starts.
    #[must_use]
    pub fn offset(&self) -> usize {
        match self {
            Self::NotAKey { offset, .. }
            | Self::Truncated { offset, .. }
            | Self::LengthOverflow { offset, .. } => *offset,
        }
    }

    /// Number of bytes in the span this error covers. Never 0.
    #[must_use]
    pub fn count(&self) -> usize {
        match self {
            Self::NotAKey { count, .. }
            | Self::Truncated { count, .. }
            | Self::LengthOverflow { count, .. } => *count,
        }
    }
}

/// Errors returned by [`crate::encode`] and by `encode_to_bytes` (feature `bytes`).
///
/// Every field state [`crate::decode`] can produce re-encodes; a state it
/// cannot produce, or a value the tag's wire range cannot hold, is one of
/// these. On `Err` the output buffer is untouched.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum KlvEncodeError {
    /// The field is in a state the tag cannot carry on the wire: over-range
    /// (`AtLeast`), an undefined raw code (`Invalid::Undefined`), or a sender
    /// error whose raw code is not the tag's own sentinel, including
    /// any sender error on an unsigned tag or on Tag 65.
    #[error("tag {tag} cannot carry the {} state {kind:?}", kind.name())]
    #[non_exhaustive]
    Unencodable {
        /// ST 0601 tag number of the field.
        tag: u32,
        /// The state the tag cannot carry.
        kind: Kind,
    },
    /// The field's value lies outside the tag's engineering range (inclusive
    /// at both ends), or is NaN.
    #[error("tag {tag} value is outside the tag's range or NaN")]
    #[non_exhaustive]
    OutOfRange {
        /// ST 0601 tag number of the field.
        tag: u32,
    },
}

/// The words that name an item's tag in a message, or nothing when the tag
/// was not read.
struct TagPrefix(Option<u32>);

impl fmt::Display for TagPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(tag) => write!(f, "Tag {tag} "),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn item_overrun_message_names_the_tag_that_was_read() {
        let err = KlvDecodeError::ItemOverrun {
            tag: Some(130),
            offset: 27,
        };
        assert_eq!(
            err.to_string(),
            "Tag 130 item at offset 27 runs past the packet's declared end"
        );
    }

    #[test]
    fn item_overrun_message_names_no_tag_when_the_end_falls_inside_it() {
        let err = KlvDecodeError::ItemOverrun {
            tag: None,
            offset: 27,
        };
        assert_eq!(
            err.to_string(),
            "item at offset 27 runs past the packet's declared end"
        );
    }
}
