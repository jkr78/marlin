//! The parsed-sentence borrow type.

use alloc::vec::Vec;

use crate::TagBlocks;

/// A single NMEA 0183 sentence, borrowed from the buffer it was read from.
///
/// `RawSentence` is zero-copy: every slice field borrows from that
/// buffer. For a sentence that a sentence source yields, the buffer is
/// the source's own: the lifetime `'a` ties the `RawSentence` to the
/// `&mut self` borrow of the call that produced it, so exactly one
/// `RawSentence` can exist at a time per source. To keep a sentence's
/// contents across another `feed` or `next_sentence` call, copy the needed
/// fields into owned data before proceeding.
///
/// One usually comes from a sentence source. To build one from parts held
/// elsewhere, such as an owned copy, call [`RawSentence::new`] and assign
/// the fields it does not take.
///
/// # Invariants
///
/// The parser guarantees, before constructing a `RawSentence`:
///
/// - `start_delimiter` is either `b'$'` or `b'!'`.
/// - `raw` is the complete sentence (from the `$`/`!` to the last hex
///   digit of the checksum, inclusive of both, or to the last byte of
///   the body when the sentence has no checksum) with any terminator
///   already stripped.
/// - `talker` is `Some([_, _])` for standard sentences — two bytes
///   naming the kind of device that sent it (e.g. `GP`, `IN`, `AI`),
///   ASCII in conforming input, which the parser does not check. For
///   **proprietary** sentences beginning with `$P` (e.g. `$PSXN`,
///   `$PRDID`, `$PGRMT`), `talker` is `None` and the full address
///   including the leading `P` lives in `sentence_type`. Proprietary
///   sentences have no standardized talker/type split, so `Option` makes
///   the distinction explicit.
/// - `sentence_type` is a valid UTF-8 `&str` (in practice always ASCII).
///   For standard sentences it's what follows the 2-byte talker up to
///   the first comma, or to the end of the body when the sentence has
///   no field (e.g. `"GGA"`, `"VDM"`); its length is not checked, so it
///   is empty
///   for a sentence that has only a talker. For proprietary sentences
///   it's the whole address including `P` (e.g. `"PSXN"`, `"PRDID"`).
/// - `fields` contains one element per comma-separated field of the payload;
///   **empty fields are preserved as empty slices**. Many NMEA sentences
///   use empty fields to mean "no data available" and this distinction is
///   essential downstream.
/// - `checksum_ok` is `true` when the sentence has a checksum: the XOR
///   of all bytes strictly between the start delimiter and `*` then
///   equals the value expressed by the two hex digits after `*`. It is
///   `false` when the sentence has no checksum, which only a source
///   whose checksum policy is
///   [`ChecksumPolicy::Optional`](crate::ChecksumPolicy::Optional)
///   yields. A sentence whose checksum failed is never a `RawSentence`:
///   it is returned as an [`EnvelopeError::ChecksumMismatch`][mismatch]
///   under either policy.
/// - `tag_blocks` holds every NMEA 4.10 TAG block `\<content>*hh\` that
///   stood directly before the sentence, in the order sent, and is empty
///   when there was none. A TAG block whose own checksum mismatches does
///   **not** reject the sentence (ADR-0006);
///   [`TagBlock::checksum_ok`](crate::TagBlock::checksum_ok) reports it,
///   for each TAG block on its own.
///
/// [mismatch]: crate::EnvelopeError::ChecksumMismatch
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RawSentence<'a> {
    /// The TAG block run that stood directly before the sentence: every
    /// NMEA 4.10 TAG block of it, in the order sent. Empty if the
    /// sentence had none.
    pub tag_blocks: TagBlocks<'a>,

    /// The sentence from the start delimiter up to and including the
    /// final checksum hex digit, with any terminator stripped. For a
    /// sentence with no checksum it ends at the last byte of the body.
    pub raw: &'a [u8],

    /// `b'$'` for data sentences, `b'!'` for encapsulation sentences
    /// (AIVDM/AIVDO).
    pub start_delimiter: u8,

    /// Two-byte talker ID for standard sentences (e.g. `Some(*b"GP")`,
    /// `Some(*b"IN")`, `Some(*b"AI")`). `None` for proprietary sentences
    /// beginning with `$P`, which have no standardized talker/type split;
    /// for those, the full address including the `P` is in
    /// [`sentence_type`](Self::sentence_type).
    pub talker: Option<[u8; 2]>,

    /// The sentence type tag. For standard sentences, what follows the
    /// talker up to the first comma, or to the end of the body when the
    /// sentence has no field (e.g. `"GGA"`, `"VDM"`); its length is not
    /// checked.
    /// For proprietary `$P...` sentences, the full address including the
    /// leading `P` (e.g. `"PSXN"`, `"PRDID"`). Always ASCII in practice.
    pub sentence_type: &'a str,

    /// Payload fields, comma-separated, **empty fields preserved as empty
    /// slices**.
    pub fields: Vec<&'a [u8]>,

    /// Whether the sentence has a checksum, which then matched. `false`
    /// for a sentence with no checksum, which a source yields only when
    /// its checksum policy is
    /// [`ChecksumPolicy::Optional`](crate::ChecksumPolicy::Optional).
    pub checksum_ok: bool,
}

impl<'a> RawSentence<'a> {
    /// A sentence made of the given parts, with an empty TAG block run
    /// and `checksum_ok` set, as a source yields one that had no TAG
    /// block.
    ///
    /// Nothing is checked: the caller keeps `talker`, `sentence_type` and
    /// `fields` in agreement with `raw`, which the parser does by
    /// deriving them from it.
    #[must_use]
    pub fn new(
        raw: &'a [u8],
        start_delimiter: u8,
        talker: Option<[u8; 2]>,
        sentence_type: &'a str,
        fields: Vec<&'a [u8]>,
    ) -> Self {
        Self {
            tag_blocks: TagBlocks::default(),
            raw,
            start_delimiter,
            talker,
            sentence_type,
            fields,
            checksum_ok: true,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use alloc::vec;

    use super::RawSentence;
    use crate::{
        parse,
        testing::{build_sentence, build_with_tag, closed_tag_block},
        TagBlocks,
    };

    #[test]
    fn new_builds_what_the_parser_returns_for_a_sentence_without_a_tag_block() {
        let bytes = build_sentence(b"GPHDT,90.0,T");

        let built = RawSentence::new(
            &bytes,
            b'$',
            Some(*b"GP"),
            "HDT",
            vec![b"90.0".as_slice(), b"T"],
        );

        assert_eq!(built, parse(&bytes).unwrap());
        assert!(built.tag_blocks.is_empty());
        assert!(built.checksum_ok);
    }

    #[test]
    fn new_and_an_assigned_tag_block_run_build_what_the_parser_returns() {
        let sentence = build_sentence(b"GPHDT,90.0,T");
        let bytes = build_with_tag(b"s:r1", b"GPHDT,90.0,T");
        let run = closed_tag_block(b"s:r1");

        let mut built = RawSentence::new(
            &sentence,
            b'$',
            Some(*b"GP"),
            "HDT",
            vec![b"90.0".as_slice(), b"T"],
        );
        built.tag_blocks = TagBlocks::parse(&run).unwrap();

        assert_eq!(built, parse(&bytes).unwrap());
    }
}
