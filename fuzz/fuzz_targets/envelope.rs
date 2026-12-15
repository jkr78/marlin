//! Fuzz target for the envelope's two sources.
//!
//! Feeds arbitrary bytes into [`Streaming`] and drains every available
//! sentence, then feeds them to [`OneShot`] as one frame. The contracts
//! being fuzzed:
//!
//! - **no panic, ever**, regardless of input. Malformed bytes must surface
//!   as [`EnvelopeError`] variants;
//! - after [`Streaming::clear`], the parser yields what a new one yields
//!   for the same bytes: nothing fed before the clear shows after it,
//!   whether or not the sentences were pulled first, and with a maximum
//!   line length small enough that lines before the clear pass it;
//! - a stream yields the same results, and leaves the same bytes
//!   unconsumed, whether it is fed whole or in two parts, under the
//!   default maximum line length and under a small one;
//! - `next_sentence` yields what `next_line` yields, less the lone TAG
//!   block runs, and leaves the same bytes unconsumed;
//! - a TAG block run a parser yields reads back from its own bytes, and
//!   a lone one is never empty;
//! - [`parse_line`] answers as [`parse`] does, except for a lone TAG
//!   block run, which it returns, and [`OneShot`] yields the line it
//!   returns;
//! - [`OneShot`] answers for a frame as [`parse`] does, and yields nothing
//!   exactly when the frame holds no sentence and no fault: it is blank,
//!   or it holds only well-formed TAG blocks;
//! - feeds made before a pull are one frame, and a frame gets one answer;
//! - a frame never costs the next one: a good frame fed after any bytes
//!   parses as it does alone;
//! - a [`Streaming`] whose checksum policy is
//!   [`ChecksumPolicy::Optional`] answers as one that requires the
//!   checksum, result by result and leaving the same bytes unconsumed,
//!   except where that one reports a sentence with no `*`;
//! - a [`OneShot`] with that policy answers for a frame when one that
//!   requires the checksum does, never with a missing `*`, and a sentence
//!   it yields with a checksum is the one [`parse`] reads;
//! - a sentence yielded with `checksum_ok` `false` has no `*` and no
//!   line end in it, and in one-shot it is the first line of the frame
//!   after the TAG block run; one yielded with it `true` ends in `*` and
//!   two hex digits;
//! - the contracts on a split stream and on the two pulls hold under
//!   either policy.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run envelope
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_nmea_envelope::{
    parse, parse_line, ChecksumPolicy, EnvelopeError, Line, OneShot, RawSentence, Streaming,
    TagBlocks, DEFAULT_MAX_LINE_LEN,
};

/// A maximum line length that lines of the input often pass: the
/// shortest sentence with a talker is 11 bytes.
const SMALL_MAX_LINE_LEN: usize = 16;

/// Both checksum policies, for the contracts that hold under either.
const POLICIES: [ChecksumPolicy; 2] = [ChecksumPolicy::Required, ChecksumPolicy::Optional];

/// A whole frame, fed to [`OneShot`] after the fuzzed one. It has no TAG
/// block, so one left over from the frame before would show.
const GOOD_FRAME: &[u8] = b"$GPGGA,123519*77";

fuzz_target!(|data: &[u8]| {
    let mut parser = Streaming::new();

    // Split the input at arbitrary boundaries to exercise the streaming
    // buffer's fragmentation handling. Using a deterministic split based
    // on the data itself keeps the harness stateless.
    let split_at = data.len() / 2;
    let (head, tail) = data.split_at(split_at);

    parser.feed(head);
    drain(&mut parser);
    parser.feed(tail);
    drain(&mut parser);

    // An uneven split, under a small maximum line length: a line past
    // the maximum that the clear cut would show in what follows.
    let (before, after) = data.split_at(data.len() - data.len() / 4);
    for pull_first in [true, false] {
        let mut cleared = Streaming::new().with_max_line_len(SMALL_MAX_LINE_LEN);
        cleared.feed(before);
        if pull_first {
            drain(&mut cleared);
        }
        cleared.clear();
        cleared.feed(after);
        let mut fresh = Streaming::new().with_max_line_len(SMALL_MAX_LINE_LEN);
        fresh.feed(after);
        assert_eq!(
            results(&mut cleared),
            results(&mut fresh),
            "a cleared parser differs from a new one (pull_first: {pull_first})"
        );
    }

    // Fed whole or in the two parts above, a stream yields the same,
    // whatever its length and whatever the maximum line length.
    for max_line_len in [DEFAULT_MAX_LINE_LEN, SMALL_MAX_LINE_LEN] {
        for policy in POLICIES {
            let source = || {
                Streaming::new()
                    .with_max_line_len(max_line_len)
                    .with_checksum_policy(policy)
            };
            let mut whole = source();
            whole.feed(data);
            let fed_whole = results(&mut whole);
            let mut split = source();
            split.feed(head);
            let mut fed_in_two = results(&mut split);
            split.feed(tail);
            fed_in_two.extend(results(&mut split));
            assert_eq!(
                fed_in_two, fed_whole,
                "the results depend on how the stream is split ({policy:?}, maximum {max_line_len})"
            );
            assert_eq!(
                split.clear(),
                whole.clear(),
                "the unconsumed bytes depend on how the stream is split ({policy:?}, maximum {max_line_len})"
            );
        }
    }

    // Pulled as lines, a stream yields the same sentences and errors,
    // with the lone TAG block runs between them.
    for policy in POLICIES {
        let mut by_sentence = Streaming::new().with_checksum_policy(policy);
        by_sentence.feed(data);
        let sentences = results(&mut by_sentence);
        let mut by_line = Streaming::new().with_checksum_policy(policy);
        by_line.feed(data);
        let mut sentences_of_lines = Vec::new();
        while let Some(answer) = by_line.next_line() {
            match answer {
                Ok(Line::TagBlocks(run)) => {
                    assert!(!run.is_empty(), "a lone TAG block run is empty");
                    check_run(run);
                }
                Ok(Line::Sentence(sentence)) => {
                    check_run(sentence.tag_blocks);
                    check_checksum_status(&sentence);
                    sentences_of_lines.push(format!("{:?}", Ok::<_, EnvelopeError>(sentence)));
                }
                Ok(_) => unreachable!("a line is a sentence or a lone TAG block run"),
                Err(error) => sentences_of_lines.push(format!("{:?}", Err::<(), _>(error))),
            }
        }
        assert_eq!(
            sentences_of_lines, sentences,
            "next_sentence differs from next_line without the lone TAG block runs ({policy:?})"
        );
        assert_eq!(
            by_line.clear(),
            by_sentence.clear(),
            "the unconsumed bytes depend on which pull was used ({policy:?})"
        );
    }

    // `parse_line` answers as `parse` does, except for a lone TAG block
    // run, which is valid and holds no sentence for `parse` to return.
    match parse_line(data) {
        Ok(Line::Sentence(sentence)) => assert_eq!(Ok(sentence), parse(data)),
        Ok(Line::TagBlocks(run)) => {
            assert!(!run.is_empty(), "a lone TAG block run is empty");
            check_run(run);
            assert_eq!(parse(data), Err(EnvelopeError::MissingStartDelimiter));
        }
        Ok(_) => unreachable!("a line is a sentence or a lone TAG block run"),
        Err(error) => assert_eq!(Err(error), parse(data)),
    }

    // A frame with no sentence and no fault: blank, or TAG blocks alone.
    // `parse` says so with `MissingStartDelimiter`, which it also gives
    // for junk; junk does not open with a backslash.
    let frame = less_one_terminator(data);
    let no_sentence = parse(data) == Err(EnvelopeError::MissingStartDelimiter)
        && (frame.is_empty() || frame.first() == Some(&b'\\'));

    let mut one_shot = OneShot::new();
    one_shot.feed(data);
    match one_shot.next_sentence() {
        Some(answer) => {
            assert!(
                !no_sentence,
                "one-shot answered for a frame with no sentence and no fault"
            );
            assert_eq!(
                answer,
                parse(data),
                "one-shot answers differently from parse"
            );
        }
        None => assert!(
            no_sentence,
            "one-shot yielded nothing for a frame with a sentence or a fault"
        ),
    }
    assert!(
        one_shot.next_sentence().is_none(),
        "a frame was answered twice"
    );

    // As a line, the frame gets the answer `parse_line` gives, and none
    // when it is blank.
    let mut one_shot_line = OneShot::new();
    one_shot_line.feed(data);
    match one_shot_line.next_line() {
        Some(answer) => assert_eq!(
            answer,
            parse_line(data),
            "one-shot answers differently from parse_line"
        ),
        None => assert!(
            frame.is_empty(),
            "one-shot yielded no line for a frame that is not blank"
        ),
    }
    assert!(
        one_shot_line.next_line().is_none(),
        "a frame was answered twice as a line"
    );

    // Feeds made before a pull are one frame.
    let mut joined = OneShot::new();
    joined.feed(head);
    joined.feed(tail);
    let mut fed_at_once = OneShot::new();
    fed_at_once.feed(data);
    assert_eq!(
        joined.next_sentence(),
        fed_at_once.next_sentence(),
        "two feeds before a pull are not one frame"
    );

    one_shot.feed(GOOD_FRAME);
    assert_eq!(
        one_shot.next_sentence(),
        Some(parse(GOOD_FRAME)),
        "a frame cost the one after it"
    );
    assert!(parse(GOOD_FRAME).is_ok(), "the good frame is not good");

    // With the checksum optional, a stream yields what it yields with
    // the checksum required, result by result, except where the latter
    // reports a sentence with no `*`.
    {
        let mut required = Streaming::new();
        required.feed(data);
        let mut optional = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        optional.feed(data);
        loop {
            let with_required = required.next_sentence();
            let with_optional = optional.next_sentence();
            if let Some(Ok(sentence)) = &with_optional {
                check_run(sentence.tag_blocks);
                check_checksum_status(sentence);
            }
            let no_star = with_required == Some(Err(EnvelopeError::MissingChecksumDelimiter));
            let (Some(with_required), Some(with_optional)) = (&with_required, &with_optional)
            else {
                assert_eq!(
                    with_required, with_optional,
                    "one policy yields more results than the other"
                );
                break;
            };
            if no_star {
                // The sentence, an error of its own, or the same error
                // when a start byte and no line end cut it short.
                assert!(
                    !matches!(with_optional, Ok(sentence) if sentence.checksum_ok),
                    "a sentence with no `*` was yielded as one with a checksum"
                );
            } else {
                assert_eq!(
                    with_optional, with_required,
                    "the policies differ on a result that is not a missing `*`"
                );
            }
        }
        assert_eq!(
            optional.clear(),
            required.clear(),
            "the unconsumed bytes depend on the checksum policy"
        );
    }

    // In one-shot the frame gets an answer under one policy when it does
    // under the other, and the answers differ only for a sentence with
    // no checksum.
    let mut optional = OneShot::new().with_checksum_policy(ChecksumPolicy::Optional);
    optional.feed(data);
    match optional.next_sentence() {
        Some(Ok(sentence)) => {
            assert!(!no_sentence, "a frame with no sentence yielded one");
            check_run(sentence.tag_blocks);
            check_checksum_status(&sentence);
            // A sentence with a checksum is the one `parse` reads. One
            // with none is the first line of the frame after the TAG
            // block run, which `parse` reads on from when a `*` stands
            // after its line end.
            if sentence.checksum_ok {
                assert_eq!(Ok(sentence), parse(data));
            } else {
                let after_run = &data[sentence.tag_blocks.as_bytes().len()..];
                assert_eq!(
                    Some(sentence.raw),
                    after_run.split(|b| matches!(b, b'\r' | b'\n')).next(),
                    "a sentence with no checksum is not the first line of its frame"
                );
            }
        }
        Some(Err(error)) => {
            assert!(!no_sentence, "a frame with no sentence yielded an error");
            assert_ne!(
                error,
                EnvelopeError::MissingChecksumDelimiter,
                "one-shot with an optional checksum reported a missing `*`"
            );
            assert!(
                parse(data) == Err(error.clone())
                    || matches!(
                        error,
                        EnvelopeError::TalkerTooShort | EnvelopeError::InvalidUtf8InSentenceType
                    ),
                "an optional checksum changed an error that is not about the checksum"
            );
        }
        None => assert!(
            no_sentence,
            "one-shot with an optional checksum yielded nothing for a sentence or a fault"
        ),
    }
    assert!(
        optional.next_sentence().is_none(),
        "a frame was answered twice with an optional checksum"
    );
});

/// A sentence with a checksum ends in `*` and two hex digits. One with
/// none is marked so and holds neither a `*` nor a line end.
fn check_checksum_status(sentence: &RawSentence<'_>) {
    if sentence.checksum_ok {
        assert!(
            matches!(sentence.raw, [.., b'*', high, low]
                if high.is_ascii_hexdigit() && low.is_ascii_hexdigit()),
            "a sentence with a checksum does not end in `*` and two hex digits"
        );
    } else {
        assert!(
            !sentence
                .raw
                .iter()
                .any(|b| matches!(b, b'*' | b'\r' | b'\n')),
            "a sentence with no checksum holds a `*` or a line end"
        );
    }
}

/// `data` without one trailing terminator (CRLF, LF or CR), which is what
/// the envelope strips from a frame.
fn less_one_terminator(data: &[u8]) -> &[u8] {
    if let Some(rest) = data.strip_suffix(b"\r\n") {
        rest
    } else if let Some(rest) = data.strip_suffix(b"\n") {
        rest
    } else if let Some(rest) = data.strip_suffix(b"\r") {
        rest
    } else {
        data
    }
}

/// Every result the parser yields now, as its `Debug` text: the sentences
/// borrow from the parser, so they cannot be collected themselves.
fn results(parser: &mut Streaming) -> Vec<String> {
    let mut seen = Vec::new();
    while let Some(result) = parser.next_sentence() {
        seen.push(format!("{result:?}"));
    }
    seen
}

fn drain(parser: &mut Streaming) {
    while let Some(result) = parser.next_sentence() {
        // We do not care whether a sentence was successfully parsed or
        // produced an Error — only that no panic escapes. Consuming the
        // borrow each iteration lets the next call re-borrow `parser`.
        // The TAG block readers parse on request, so they are called
        // here to put them under the same contract.
        if let Ok(sentence) = result {
            check_run(sentence.tag_blocks);
        }
    }
}

/// A TAG block run a parser yielded reads back from its own bytes, and
/// walks the same from either end. The readers parse on request, so they
/// are called here to put them under the no-panic contract.
fn check_run(run: TagBlocks<'_>) {
    assert_eq!(
        TagBlocks::parse(run.as_bytes()),
        Ok(run),
        "a TAG block run does not read back from its own bytes"
    );
    let mut backward: Vec<_> = run.iter().rev().collect();
    backward.reverse();
    assert_eq!(
        backward,
        run.iter().collect::<Vec<_>>(),
        "a TAG block run walks differently from its two ends"
    );
    assert_eq!(run.len(), backward.len());
    assert_eq!(run.first(), backward.first().copied());
    assert_eq!(run.last(), backward.last().copied());
    assert_eq!(
        run.checksums_ok(),
        backward.iter().all(|tag_block| tag_block.checksum_ok)
    );
    let _ = run.source();
    let _ = run.unix_time();
    let _ = run.fields().count();
    for tag_block in run.iter() {
        let _ = tag_block.source();
        let _ = tag_block.unix_time();
        let _ = tag_block.fields().count();
    }
}
