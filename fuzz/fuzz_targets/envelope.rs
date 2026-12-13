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
//!   whether or not the sentences were pulled first, and with a buffer
//!   small enough that the bytes before the clear can overflow it;
//! - a stream that fits the buffer yields the same results, and leaves
//!   the same bytes unconsumed, whether it is fed whole or in two parts;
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
//!   parses as it does alone.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run envelope
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_nmea_envelope::{
    parse, parse_line, EnvelopeError, Line, OneShot, SentenceSource, Streaming, TagBlocks,
    DEFAULT_MAX_BUFFER_SIZE,
};

/// Maximum buffer size for the `clear` comparison: small, so that the
/// bytes before the clear often overflow it while those after do not.
const SMALL_BUFFER: usize = 16;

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

    // An uneven split: when the longer part overflows the buffer and the
    // shorter does not, a queued overflow that outlived the clear shows.
    let (before, after) = data.split_at(data.len() - data.len() / 4);
    for pull_first in [true, false] {
        let mut cleared = Streaming::with_capacity(SMALL_BUFFER);
        cleared.feed(before);
        if pull_first {
            drain(&mut cleared);
        }
        cleared.clear();
        cleared.feed(after);
        let mut fresh = Streaming::with_capacity(SMALL_BUFFER);
        fresh.feed(after);
        assert_eq!(
            results(&mut cleared),
            results(&mut fresh),
            "a cleared parser differs from a new one (pull_first: {pull_first})"
        );
    }

    // Fed whole or in the two parts above, a stream yields the same. A
    // stream longer than the buffer overflows at a place that depends on
    // the split, so it is left out.
    if data.len() <= DEFAULT_MAX_BUFFER_SIZE {
        let mut whole = Streaming::new();
        whole.feed(data);
        let fed_whole = results(&mut whole);
        let mut split = Streaming::new();
        split.feed(head);
        let mut fed_in_two = results(&mut split);
        split.feed(tail);
        fed_in_two.extend(results(&mut split));
        assert_eq!(
            fed_in_two, fed_whole,
            "the results depend on how the stream is split"
        );
        assert_eq!(
            split.clear(),
            whole.clear(),
            "the unconsumed bytes depend on how the stream is split"
        );
    }

    // Pulled as lines, a stream yields the same sentences and errors,
    // with the lone TAG block runs between them.
    let mut by_sentence = Streaming::new();
    by_sentence.feed(data);
    let sentences = results(&mut by_sentence);
    let mut by_line = Streaming::new();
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
                sentences_of_lines.push(format!("{:?}", Ok::<_, EnvelopeError>(sentence)));
            }
            Ok(_) => unreachable!("a line is a sentence or a lone TAG block run"),
            Err(error) => sentences_of_lines.push(format!("{:?}", Err::<(), _>(error))),
        }
    }
    assert_eq!(
        sentences_of_lines, sentences,
        "next_sentence differs from next_line without the lone TAG block runs"
    );
    assert_eq!(
        by_line.clear(),
        by_sentence.clear(),
        "the unconsumed bytes depend on which pull was used"
    );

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
});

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
