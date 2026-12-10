//! Fuzz target for the envelope's streaming parser.
//!
//! Feeds arbitrary bytes into [`Streaming`] and drains every available
//! sentence. The contracts being fuzzed:
//!
//! - **no panic, ever**, regardless of input. Malformed bytes must surface
//!   as [`EnvelopeError`] variants;
//! - after [`Streaming::clear`], the parser yields what a new one yields
//!   for the same bytes: nothing fed before the clear shows after it,
//!   whether or not the sentences were pulled first, and with a buffer
//!   small enough that the bytes before the clear can overflow it.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run envelope
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_nmea_envelope::{SentenceSource, Streaming};

/// Maximum buffer size for the `clear` comparison: small, so that the
/// bytes before the clear often overflow it while those after do not.
const SMALL_BUFFER: usize = 16;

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
});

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
            if let Some(tag_block) = sentence.tag_block {
                let _ = tag_block.source();
                let _ = tag_block.unix_time();
                let _ = tag_block.fields().count();
            }
        }
    }
}
