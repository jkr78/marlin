//! Fuzz target for the reassembler's fragment accounting.
//!
//! Drives `AisReassembler` directly with arbitrary headers and ticks,
//! then closes every partial still held and checks the count.
//!
//! Contract: **every fragment fed is accounted for.** It ends in a
//! completed payload, in an `Err` for that fragment, or in the
//! `fragments` count of a discard record:
//! fed = completed + errored + discarded, once no partial is held.
//!
//! Input: four bytes per step. A first byte with the top bit set is a
//! tick; any other is a fragment on one of three channels and four
//! sequential ids, with fragment counts and numbers in `0..=5` so
//! that malformed headers, replacements and completions all occur.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run ais_reassembler
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_ais::{AisError, AisReassembler, AivdmHeader};

const CHANNELS: [Option<u8>; 3] = [None, Some(b'A'), Some(b'B')];
const SEQUENTIAL_IDS: u8 = 4;

#[derive(Default)]
struct Tally {
    fed: u64,
    completed: u64,
    errored: u64,
    discarded: u64,
}

impl Tally {
    fn feed(&mut self, reassembler: &mut AisReassembler, header: &AivdmHeader<'_>) {
        self.fed += 1;
        match reassembler.feed_fragment(header) {
            Ok(Some(_)) => self.completed += u64::from(header.fragment_count),
            Ok(None) => {}
            Err(_) => self.errored += 1,
        }
        self.drain(reassembler);
    }

    fn drain(&mut self, reassembler: &mut AisReassembler) {
        while let Some(err) = reassembler.take_pending_error() {
            match err {
                AisError::ReassemblyDiscarded(d) => self.discarded += u64::from(d.fragments),
                other => panic!("queued error is not a discard record: {other:?}"),
            }
        }
    }
}

fn header(
    fragment_count: u8,
    fragment_number: u8,
    sequential_id: Option<u8>,
    channel: Option<u8>,
) -> AivdmHeader<'static> {
    AivdmHeader {
        is_own_ship: false,
        fragment_count,
        fragment_number,
        sequential_id,
        channel,
        payload: b"0",
        fill_bits: 0,
    }
}

fuzz_target!(|data: &[u8]| {
    // Few slots and a short age limit, so eviction and timeout both
    // happen within a short input.
    let mut reassembler = AisReassembler::with_timeout_ms(2, 1_000);
    let mut tally = Tally::default();

    for &[op, a, b, c] in data.as_chunks::<4>().0 {
        if op & 0x80 != 0 {
            // Any clock, backwards included.
            reassembler.tick(u64::from(u16::from_be_bytes([a, b])) * 16);
            tally.drain(&mut reassembler);
            continue;
        }
        let channel = CHANNELS[usize::from(op) % CHANNELS.len()];
        // One input in five has no sequential id.
        let sequential_id = (c % 5 != 4).then_some(c % SEQUENTIAL_IDS);
        tally.feed(
            &mut reassembler,
            &header(a % 6, b % 6, sequential_id, channel),
        );
    }

    // Close every partial still held. Fragment 255 of 255 is out of
    // order on any partial the loop above can open, so it discards the
    // partial on its key and is itself an `Err`.
    for channel in CHANNELS {
        for sequential_id in 0..SEQUENTIAL_IDS {
            tally.feed(
                &mut reassembler,
                &header(255, 255, Some(sequential_id), channel),
            );
        }
    }

    assert_eq!(reassembler.in_flight(), 0);
    assert_eq!(tally.fed, tally.completed + tally.errored + tally.discarded);
});
