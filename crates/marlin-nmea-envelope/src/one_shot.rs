//! Single-sentence parser for framed transports.

use alloc::vec::Vec;

use crate::{parser, EnvelopeError, RawSentence, SentenceSource};

/// One-sentence-per-frame NMEA envelope parser.
///
/// A frame is the unit the transport or the caller delimits: a UDP
/// datagram, or one line of a line-delimited source. Each frame is
/// expected to hold one NMEA 0183 sentence, with or without a terminator.
///
/// A pull ends the frame (ADR-0012).
/// [`next_sentence`](SentenceSource::next_sentence) answers for the bytes
/// fed since its last answer and releases them, so a frame never joins
/// the next one:
///
/// - a frame that starts with a whole sentence, after any TAG blocks,
///   yields the sentence; bytes after its checksum are ignored;
/// - a frame that is blank (empty once its terminator is stripped) or
///   holds only well-formed TAG blocks yields `None`: NMEA 0183 allows a
///   TAG block with no sentence after it, so neither is a fault;
/// - any other frame yields the error [`parse`](crate::parse) gives for
///   the same bytes, such as
///   [`MissingChecksumDelimiter`](EnvelopeError::MissingChecksumDelimiter)
///   for a truncated sentence.
///
/// [`feed`](Self::feed) may be called several times before the pull; the
/// feeds are joined into one frame, which accommodates a frame that
/// arrives across more than one read. Pull once the frame is whole: a
/// pull between two halves answers for each half.
///
/// See [`Streaming`](crate::Streaming) for the byte-stream (TCP / serial)
/// counterpart, and [`Parser`](crate::Parser) for a source mode chosen
/// at runtime.
#[derive(Debug)]
pub struct OneShot {
    buf: Vec<u8>,
    /// `true` once `next_sentence` has answered for the frame in `buf`.
    /// The answer borrows from `buf`, so the frame is released by the
    /// next `feed`, which clears the buffer before appending.
    yielded: bool,
}

impl OneShot {
    /// Create a parser with a small default initial capacity.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(256)
    }

    /// Create a parser with a specified initial buffer capacity. Useful
    /// when the caller knows the typical sentence size and wants to avoid
    /// early reallocations.
    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
            yielded: false,
        }
    }
}

impl Default for OneShot {
    fn default() -> Self {
        Self::new()
    }
}

impl SentenceSource for OneShot {
    type Item<'a>
        = RawSentence<'a>
    where
        Self: 'a;

    fn feed(&mut self, bytes: &[u8]) {
        if self.yielded {
            self.buf.clear();
            self.yielded = false;
        }
        self.buf.extend_from_slice(bytes);
    }

    fn next_sentence(&mut self) -> Option<Result<Self::Item<'_>, EnvelopeError>> {
        if self.yielded {
            // Already answered for this frame; the next feed starts a new
            // one.
            return None;
        }

        let frame = parser::strip_terminator(&self.buf);
        if frame.is_empty() || parser::holds_only_tag_blocks(frame) {
            // Nothing was fed, or the frame holds no sentence and no
            // fault. Its bytes are released here, so that they cannot
            // join the next frame.
            #[cfg(feature = "tracing")]
            if !frame.is_empty() {
                tracing::debug!(
                    bytes = self.buf.len(),
                    "released a frame of TAG blocks with no sentence"
                );
            }
            self.buf.clear();
            return None;
        }

        // Stripped a second time: a borrow of `frame` that reached the
        // return would also cover the `clear` above.
        self.yielded = true;
        Some(parser::parse_sentence(parser::strip_terminator(&self.buf)))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod tests {
    use super::*;
    use crate::testing::{
        build_sentence, build_with_bad_tag_checksum, build_with_delim_and_term,
        build_with_lowercase_checksum, build_with_tag, build_with_tag_and_terminator,
        build_with_terminator, build_with_wrong_checksum, closed_tag_block,
        closed_tag_block_with_bad_checksum, concat, unclosed_tag_block, MALFORMED_TAG_BLOCKS,
    };
    use crate::Streaming;

    /// Feeds a whole tagged frame and asserts that it parses with its own
    /// TAG block: nothing of the frame before it is left in the parser.
    fn assert_next_frame_parses(parser: &mut OneShot) {
        parser.feed(&build_with_tag(b"c:1577836801", b"INHDT,100.0,T"));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "HDT");
        assert_eq!(
            s.tag_block.map(|t| t.content),
            Some(b"c:1577836801".as_slice())
        );
    }

    // -----------------------------------------------------------------
    // Happy path + buffer lifecycle
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_parses_gga_happy_path_no_terminator() {
        let body = b"GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
        let bytes = build_sentence(body);

        let mut parser = OneShot::new();
        parser.feed(&bytes);

        let sentence = parser
            .next_sentence()
            .expect("parser yielded a result")
            .expect("sentence parsed cleanly");

        assert_eq!(sentence.start_delimiter, b'$');
        assert_eq!(sentence.talker, Some(*b"GP"));
        assert_eq!(sentence.sentence_type, "GGA");
        assert!(sentence.checksum_ok);
        assert!(sentence.tag_block.is_none());
        assert_eq!(sentence.raw, bytes.as_slice());

        assert_eq!(sentence.fields.len(), 14);
        assert_eq!(sentence.fields[0], b"123519");
        assert_eq!(sentence.fields[1], b"4807.038");
        assert_eq!(sentence.fields[2], b"N");
        assert_eq!(sentence.fields[12], b"");
        assert_eq!(sentence.fields[13], b"");
    }

    #[test]
    fn empty_buffer_yields_none() {
        let mut parser = OneShot::new();
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn after_yielded_sentence_returns_none_until_feed() {
        let bytes = build_sentence(b"GPGGA,1,2,3");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        assert!(parser.next_sentence().is_some());
        assert!(parser.next_sentence().is_none());
    }

    // -----------------------------------------------------------------
    // Terminator variants (CRLF, LF, CR, none)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_parses_sentence_with_crlf_terminator() {
        let bytes = build_with_terminator(b"INHDT,123.4,T", b"\r\n");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.talker, Some(*b"IN"));
        assert_eq!(s.sentence_type, "HDT");
        // raw must NOT include the terminator.
        assert!(!s.raw.ends_with(b"\r\n"));
        assert_eq!(s.raw.len(), bytes.len() - 2);
    }

    #[test]
    fn one_shot_parses_sentence_with_lf_only_terminator() {
        let bytes = build_with_terminator(b"GPVTG,0.0,T,0.0,M,0.0,N,0.0,K,A", b"\n");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "VTG");
        assert_eq!(s.raw.len(), bytes.len() - 1);
    }

    #[test]
    fn one_shot_parses_sentence_with_cr_only_terminator() {
        let bytes = build_with_terminator(b"GPGGA,1,2,3", b"\r");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
        assert_eq!(s.raw.len(), bytes.len() - 1);
    }

    // -----------------------------------------------------------------
    // Checksum handling (case-insensitive hex; bad checksum is Err)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_accepts_lowercase_hex_checksum() {
        let bytes = build_with_lowercase_checksum(b"GPGGA,1,2,3");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.checksum_ok);
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn one_shot_rejects_sentence_with_bad_checksum() {
        let bytes = build_with_wrong_checksum(b"GPGGA,1,2,3");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::ChecksumMismatch { expected, found }) => {
                assert_ne!(expected, found);
            }
            other => panic!("expected ChecksumMismatch, got {other:?}"),
        }
    }

    #[test]
    fn one_shot_yields_error_on_non_hex_checksum_digits() {
        // Manually craft: valid body + '*' + non-hex digits
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"$GPGGA,1,2,3*ZZ");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::InvalidChecksumDigits) => {}
            other => panic!("expected InvalidChecksumDigits, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Start-delimiter handling ($ vs !, and garbage)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_accepts_bang_start_delimiter_for_encapsulation() {
        let bytes =
            build_with_delim_and_term(b'!', b"AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0", b"");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.start_delimiter, b'!');
        assert_eq!(s.talker, Some(*b"AI"));
        assert_eq!(s.sentence_type, "VDM");
    }

    #[test]
    fn one_shot_yields_error_when_buffer_does_not_start_with_delimiter() {
        let mut parser = OneShot::new();
        parser.feed(b"garbage bytes that do not start with $ or !");
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::MissingStartDelimiter) => {}
            other => panic!("expected MissingStartDelimiter, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Field structure (empty fields preserved; no-field sentences)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_preserves_consecutive_empty_fields() {
        // Four explicit empty fields between values.
        let bytes = build_sentence(b"GPGGA,A,,,,,B");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.fields.len(), 6);
        assert_eq!(s.fields[0], b"A");
        assert_eq!(s.fields[1], b"");
        assert_eq!(s.fields[2], b"");
        assert_eq!(s.fields[3], b"");
        assert_eq!(s.fields[4], b"");
        assert_eq!(s.fields[5], b"B");
    }

    #[test]
    fn one_shot_parses_sentence_with_no_fields() {
        // $GPZDA*XX is legal though unusual: no comma, no payload.
        let bytes = build_sentence(b"GPZDA");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.talker, Some(*b"GP"));
        assert_eq!(s.sentence_type, "ZDA");
        assert_eq!(s.fields, [] as [&[u8]; 0]);
    }

    // -----------------------------------------------------------------
    // A pull ends the frame (ADR-0012)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_frame_cut_before_the_star_is_an_error_and_the_next_frame_parses() {
        let mut parser = OneShot::new();
        parser.feed(b"$GPGGA,1,2");
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MissingChecksumDelimiter
        );
        assert!(parser.next_sentence().is_none(), "one answer per frame");
        assert_next_frame_parses(&mut parser);
    }

    #[test]
    fn one_shot_frame_cut_in_the_checksum_digits_is_an_error_and_the_next_frame_parses() {
        let whole = build_sentence(b"GPGGA,1,2,3");
        let one_digit_short = &whole[..whole.len() - 1];

        let mut parser = OneShot::new();
        parser.feed(one_digit_short);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::InvalidChecksumDigits
        );
        assert_next_frame_parses(&mut parser);
    }

    #[test]
    fn one_shot_frame_with_unclosed_tag_block_is_an_error_and_the_next_frame_parses() {
        let mut parser = OneShot::new();
        parser.feed(&unclosed_tag_block(b"c:1577836800"));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );

        // An untagged frame: a parser still waiting for the closing
        // backslash would yield nothing for it.
        parser.feed(&build_sentence(b"GPGGA,1,2,3"));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
        assert!(s.tag_block.is_none());
    }

    #[test]
    fn one_shot_frame_of_tag_blocks_only_yields_none_and_keeps_them_from_the_next_frame() {
        let one = closed_tag_block(b"c:1577836800");
        let two = concat(&[&closed_tag_block(b"g:1-2-7"), &one]);
        let terminated = concat(&[&one, b"\r\n"]);
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = closed_tag_block_with_bad_checksum(b"c:1577836800");

        for tag_blocks in [one, two, terminated, bad_checksum] {
            let mut parser = OneShot::new();
            parser.feed(&tag_blocks);
            assert!(parser.next_sentence().is_none());

            parser.feed(&build_sentence(b"GPGGA,1,2,3"));
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.sentence_type, "GGA");
            assert!(
                s.tag_block.is_none(),
                "the sentence took a TAG block from the frame before it"
            );
        }
    }

    #[test]
    fn one_shot_blank_frame_yields_none_and_the_next_frame_parses() {
        for blank in [b"".as_slice(), b"\r\n", b"\n", b"\r"] {
            let mut parser = OneShot::new();
            parser.feed(blank);
            assert!(parser.next_sentence().is_none(), "blank frame {blank:?}");
            assert_next_frame_parses(&mut parser);
        }
    }

    #[test]
    fn one_shot_frame_with_a_second_or_leading_terminator_is_not_blank() {
        // One trailing terminator is stripped, as `parse` strips it.
        let leading = concat(&[b"\r\n", &build_sentence(b"GPGGA,1,2,3")]);
        let frames = [
            b"\r\n\r\n".to_vec(),
            b"\n\r".to_vec(),
            b"\r\r".to_vec(),
            b"\n\n".to_vec(),
            leading,
        ];
        for frame in frames {
            let mut parser = OneShot::new();
            parser.feed(&frame);
            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MissingStartDelimiter
            );
            assert_next_frame_parses(&mut parser);
        }
    }

    #[test]
    fn one_shot_joins_feeds_made_before_a_pull_into_one_frame() {
        let full = build_sentence(b"GPGGA,123519,4807.038,N");
        let (head, tail) = full.split_at(full.len() / 2);

        let mut parser = OneShot::new();
        parser.feed(head);
        parser.feed(tail);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
        assert_eq!(s.fields.len(), 3);
    }

    #[test]
    fn one_shot_pull_between_two_halves_of_a_frame_answers_for_each_half() {
        let full = build_sentence(b"GPGGA,123519,4807.038,N");
        let (head, tail) = full.split_at(full.len() / 2);

        let mut parser = OneShot::new();
        parser.feed(head);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MissingChecksumDelimiter
        );
        parser.feed(tail);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MissingStartDelimiter
        );
        assert_next_frame_parses(&mut parser);
    }

    #[test]
    fn one_shot_frame_cut_anywhere_in_a_tagged_sentence_never_costs_the_next_frame() {
        let tag_block = closed_tag_block(b"c:1577836800,s:st1");
        let whole = build_with_tag(b"c:1577836800,s:st1", b"AIVDM,1,1,,A,x,0");

        for cut in 0..whole.len() {
            let mut parser = OneShot::new();
            parser.feed(&whole[..cut]);

            // There is nothing to answer for when nothing was fed, and
            // when the frame is the TAG block alone, which is valid.
            let no_sentence = cut == 0 || cut == tag_block.len();
            match parser.next_sentence() {
                None => assert!(no_sentence, "frame cut at byte {cut} yielded nothing"),
                Some(Err(_)) => assert!(!no_sentence, "frame cut at byte {cut} is an error"),
                Some(Ok(s)) => panic!("frame cut at byte {cut} parsed as {s:?}"),
            }
            assert_next_frame_parses(&mut parser);
        }
    }

    #[test]
    fn one_shot_answers_as_parse_does_for_the_same_frame() {
        let good = build_sentence(b"GPGGA,1,2,3");
        let frames = [
            good.clone(),
            build_with_terminator(b"GPGGA,1,2,3", b"\r\n"),
            build_with_tag(b"c:1577836800", b"GPGGA,1,2,3"),
            build_with_bad_tag_checksum(b"c:1577836800", b"GPGGA,1,2,3"),
            build_with_wrong_checksum(b"GPGGA,1,2,3"),
            b"$GPGGA,1,2".to_vec(),
            good[..good.len() - 1].to_vec(),
            b"garbage".to_vec(),
            unclosed_tag_block(b"c:1577836800"),
            concat(&[&closed_tag_block(b"c:1577836800"), b"junk"]),
            concat(&[&good, &build_sentence(b"INHDT,100.0,T")]),
            concat(&[&good, b"junk"]),
            concat(&[
                &closed_tag_block(b"c:1577836800"),
                &build_with_tag(b"s:relay", b"GPGGA,1,2,3"),
            ]),
            concat(&[
                &closed_tag_block(b"c:1577836800"),
                &closed_tag_block(b"s:relay"),
                &build_with_wrong_checksum(b"GPGGA,1,2,3"),
            ]),
        ];
        for frame in frames {
            let mut parser = OneShot::new();
            parser.feed(&frame);
            assert_eq!(
                parser.next_sentence(),
                Some(crate::parse(&frame)),
                "frame {:?}",
                core::str::from_utf8(&frame)
            );
        }
    }

    // -----------------------------------------------------------------
    // Proprietary ($P...) sentence handling
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_parses_psxn_proprietary_with_no_talker() {
        let bytes = build_sentence(b"PSXN,23,1.2,3.4,5.6,7.8");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        // Proprietary: no standardized talker/type split.
        assert_eq!(s.talker, None);
        assert_eq!(s.sentence_type, "PSXN");
        assert_eq!(s.fields.len(), 5);
        assert_eq!(s.fields[0], b"23"); // PSXN subtype
    }

    #[test]
    fn one_shot_parses_prdid_proprietary_with_no_talker() {
        let bytes = build_sentence(b"PRDID,-1.5,2.5,123.4");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.talker, None);
        assert_eq!(s.sentence_type, "PRDID");
        assert_eq!(s.fields.len(), 3);
        assert_eq!(s.fields[0], b"-1.5");
    }

    #[test]
    fn one_shot_encapsulation_bang_never_treated_as_proprietary() {
        // `!P...` is not a thing in NMEA but verify our rule is scoped
        // to `$` specifically. We construct `!PAIVX,...` (nonsense but
        // syntactically valid) and expect normal talker/type split.
        let bytes = build_with_delim_and_term(b'!', b"PAIVX,1,2", b"");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.start_delimiter, b'!');
        assert_eq!(s.talker, Some(*b"PA")); // standard split, NOT proprietary
        assert_eq!(s.sentence_type, "IVX");
    }

    // -----------------------------------------------------------------
    // TAG block handling (ADR-0006)
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_parses_sentence_with_tag_block_valid_checksum() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1,2,3");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(
            s.tag_block.map(|t| t.content),
            Some(b"c:1577836800".as_slice())
        );
        assert_eq!(s.sentence_type, "GGA");
        // raw must NOT include the TAG block.
        assert!(s.raw.starts_with(b"$GPGGA"));
        assert!(s.checksum_ok);
    }

    #[test]
    fn one_shot_accepts_tag_block_with_invalid_tag_checksum() {
        // ADR-0006: a bad TAG block checksum is advisory, not fatal.
        let bytes = build_with_bad_tag_checksum(b"c:12345", b"GPGGA,1,2,3");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:12345".as_slice()));
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn one_shot_parses_tag_block_with_crlf_terminator() {
        let bytes = build_with_tag_and_terminator(b"c:9999", b"INHDT,100.0,T", b"\r\n");
        let mut parser = OneShot::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:9999".as_slice()));
        assert_eq!(s.sentence_type, "HDT");
    }

    #[test]
    fn one_shot_yields_malformed_tag_block_when_junk_follows_the_tag_block() {
        let mut parser = OneShot::new();
        parser.feed(&concat(&[
            &closed_tag_block(b"c:1577836800"),
            b"not-a-sentence",
        ]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
    }

    // -----------------------------------------------------------------
    // Several TAG blocks before one sentence
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_yields_a_sentence_after_several_tag_blocks_with_the_last_one() {
        // As a relay sends it: its own TAG block after the one that was
        // there, directly before the sentence.
        let relayed = build_with_tag(b"s:relay", b"INHDT,100.0,T");
        let two = concat(&[&closed_tag_block(b"c:1577836800"), &relayed]);
        let three = concat(&[&closed_tag_block(b"g:1-1-7"), &two]);
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &relayed,
        ]);

        for frame in [two, three, bad_checksum] {
            let mut parser = OneShot::new();
            parser.feed(&frame);
            let s = parser.next_sentence().unwrap().unwrap();
            let tag_block = s.tag_block.unwrap();
            assert_eq!(tag_block.content, b"s:relay");
            assert!(tag_block.checksum_ok);
            assert_eq!(s.sentence_type, "HDT");
        }
    }

    #[test]
    fn one_shot_reports_the_checksum_of_the_last_of_several_tag_blocks() {
        let frame = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_bad_tag_checksum(b"s:relay", b"INHDT,100.0,T"),
        ]);
        let mut parser = OneShot::new();
        parser.feed(&frame);
        let s = parser.next_sentence().unwrap().unwrap();
        let tag_block = s.tag_block.unwrap();
        assert_eq!(tag_block.content, b"s:relay");
        assert!(!tag_block.checksum_ok);
    }

    #[test]
    fn one_shot_gives_a_faulty_sentence_after_several_tag_blocks_its_own_error() {
        let tag_blocks = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
        ]);
        let good = build_sentence(b"INHDT,100.0,T");
        let one_digit_short = &good[..good.len() - 1];

        let mut parser = OneShot::new();
        parser.feed(&concat(&[
            &tag_blocks,
            &build_with_wrong_checksum(b"INHDT,100.0,T"),
        ]));
        assert!(matches!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::ChecksumMismatch { .. }
        ));

        parser.feed(&concat(&[&tag_blocks, b"$INHDT,100.0"]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MissingChecksumDelimiter
        );

        parser.feed(&concat(&[&tag_blocks, one_digit_short]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::InvalidChecksumDigits
        );
    }

    #[test]
    fn one_shot_yields_malformed_tag_block_for_one_among_several() {
        let relayed = build_with_tag(b"s:relay", b"INHDT,100.0,T");
        let sentence = build_sentence(b"INHDT,100.0,T");
        for malformed in MALFORMED_TAG_BLOCKS {
            // Before a well-formed TAG block, and after one.
            let first = concat(&[malformed, &relayed]);
            let last = concat(&[&closed_tag_block(b"c:1577836800"), malformed, &sentence]);
            for frame in [first, last] {
                let mut parser = OneShot::new();
                parser.feed(&frame);
                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::MalformedTagBlock,
                    "frame {:?}",
                    core::str::from_utf8(&frame)
                );
            }
        }
    }

    #[test]
    fn one_shot_yields_malformed_tag_block_for_junk_after_several_tag_blocks() {
        let mut parser = OneShot::new();
        parser.feed(&concat(&[
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
            b"junk",
        ]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
    }

    #[test]
    fn one_shot_and_streaming_agree_on_tag_blocks_before_a_sentence() {
        let relayed = build_with_tag(b"s:relay", b"INHDT,100.0,T");
        let sentence = build_sentence(b"INHDT,100.0,T");
        let two_tag_blocks = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
        ]);
        let frames = [
            relayed.clone(),
            concat(&[&closed_tag_block(b"c:1577836800"), &relayed]),
            concat(&[
                &closed_tag_block(b"g:1-1-7"),
                &closed_tag_block(b"c:1577836800"),
                &relayed,
            ]),
            concat(&[
                &closed_tag_block_with_bad_checksum(b"c:1577836800"),
                &relayed,
            ]),
            // A faulty sentence after two TAG blocks: its own error from both.
            concat(&[
                &two_tag_blocks,
                &build_with_wrong_checksum(b"INHDT,100.0,T"),
            ]),
            concat(&[&two_tag_blocks, b"$INHDT,100.0"]),
            concat(&[&two_tag_blocks, &sentence[..sentence.len() - 1]]),
        ];
        for frame in frames {
            let mut one_shot = OneShot::new();
            one_shot.feed(&frame);
            let mut streaming = Streaming::new();
            streaming.feed(&frame);
            streaming.feed(b"\r\n");

            let from_one_shot = one_shot.next_sentence();
            assert!(
                from_one_shot.is_some(),
                "frame {:?}",
                core::str::from_utf8(&frame)
            );
            assert_eq!(from_one_shot, streaming.next_sentence());
            assert!(streaming.next_sentence().is_none());
        }
    }

    // -----------------------------------------------------------------
    // Reset/recovery
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_resets_after_yielding_error() {
        // First: a bad-checksum sentence. Parser yields ChecksumMismatch and
        // marks itself yielded. Next feed should start cleanly.
        let mut parser = OneShot::new();
        parser.feed(&build_with_wrong_checksum(b"GPGGA,1,2,3"));
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::ChecksumMismatch { .. }) => {}
            other => panic!("expected ChecksumMismatch first, got {other:?}"),
        }

        // Second: a clean sentence via a new feed.
        parser.feed(&build_sentence(b"INHDT,100.0,T"));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "HDT");
        assert!(s.checksum_ok);
    }
}
