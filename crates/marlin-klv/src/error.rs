use marlin_field::Kind;

/// Errors returned by [`crate::decode`] and [`crate::precision_timestamp_us`].
///
/// A decode fails only for a structural reason: the input ends before the
/// packet does, a length too large for the platform, a wrong local-set key,
/// bytes after the end the outer length declares, an item that runs past
/// that end, a checksum that is missing, is not the final item or
/// mismatches, a Tag 1 or a Tag 2 that occurs more than once, or the one
/// mandatory field, the Tag 2 precision timestamp, absent or malformed. A
/// field's value never fails the set: a scaled tag carrying the ST 0601
/// sentinel, a known tag with the wrong wire length, or a scaled tag or
/// Tag 65 that occurs more than once decodes to a field state on the
/// [`St0601`](crate::St0601) field. The crate never panics; malformed
/// input always surfaces as one of these.
///
/// When a packet has several faults, [`crate::decode`] reports the first
/// of: framing, [`MissingChecksum`](Self::MissingChecksum),
/// [`BadChecksum`](Self::BadChecksum), [`RepeatedTag`](Self::RepeatedTag)
/// for Tag 1, `RepeatedTag` for Tag 2, [`BadTimestamp`](Self::BadTimestamp).
/// Framing is itself in order: [`Truncated`](Self::Truncated) for an input
/// shorter than the key, or [`BadKey`](Self::BadKey); `Truncated` or
/// [`LengthOverflow`](Self::LengthOverflow) for the outer length;
/// [`TrailingBytes`](Self::TrailingBytes); then
/// [`ItemOverrun`](Self::ItemOverrun) or `LengthOverflow` for the first
/// item that has one. The mismatch comes before the repeats because one
/// flipped bit can turn any tag byte into 1 or 2, and corruption is not
/// reported as a repeat.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum KlvDecodeError {
    /// The input ended before the 16-byte key, the octets of the outer
    /// length, or the bytes the outer length declares. More input could
    /// complete the packet; an item that runs past the declared end is
    /// [`ItemOverrun`](Self::ItemOverrun) instead.
    #[error("input truncated: needed {needed} bytes at offset {offset}, had {available}")]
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
    /// several back to back can cut the input at `offset`.
    #[error("{count} bytes after the packet's declared end at offset {offset}")]
    TrailingBytes {
        /// Byte offset of the end the outer length declares, which is the
        /// length of the packet.
        offset: usize,
        /// Number of bytes from `offset` to the end of the input.
        count: usize,
    },
    /// An item's length octets or its value run past the end the outer
    /// length declares, so the item lengths and the outer length disagree.
    /// The input ends at the declared end, and more input cannot complete
    /// the packet.
    #[error("Tag {tag} item at offset {offset} runs past the packet's declared end")]
    ItemOverrun {
        /// The tag of the item.
        tag: u8,
        /// Byte offset of the item's tag byte.
        offset: usize,
    },
    /// The Tag 1 checksum in the final item does not match the BCC computed
    /// over every byte before its value, an earlier Tag 1 included.
    #[error("checksum mismatch: computed {computed:#06x}, embedded {embedded:#06x}")]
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
    RepeatedTag {
        /// The tag that is repeated: 1 or 2.
        tag: u8,
    },
    /// The set carries no readable Tag 2 precision timestamp, the one mandatory
    /// field: the item is absent, or its value is not 8 bytes.
    #[error("Tag 2 precision timestamp absent or not 8 bytes")]
    BadTimestamp,
    /// The first 16 bytes of the input are not the UAS Datalink LS universal label
    /// ([`crate::UAS_LS_KEY`]).
    #[error("local-set key is not the UAS Datalink LS UL")]
    BadKey,
}

/// Errors returned by [`crate::encode`] and by `encode_to_bytes` (feature `bytes`).
///
/// Every field state [`crate::decode`] can produce re-encodes; a state it
/// cannot produce, or a value the tag's wire range cannot hold, is one of
/// these. On `Err` the output buffer is untouched.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum KlvEncodeError {
    /// The field is in a state the tag cannot carry on the wire: over-range
    /// (`AtLeast`), an undefined raw code (`Invalid::Undefined`), or a sender
    /// error whose raw code is not the tag's own sentinel, including
    /// any sender error on an unsigned tag or on Tag 65.
    #[error("tag {tag} cannot carry the {} state {kind:?}", kind.name())]
    Unencodable {
        /// ST 0601 tag number of the field.
        tag: u8,
        /// The state the tag cannot carry.
        kind: Kind,
    },
    /// The field's value lies outside the tag's engineering range (inclusive
    /// at both ends), or is NaN.
    #[error("tag {tag} value is outside the tag's range or NaN")]
    OutOfRange {
        /// ST 0601 tag number of the field.
        tag: u8,
    },
}
