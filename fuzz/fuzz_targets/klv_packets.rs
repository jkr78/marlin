//! Fuzz target for the KLV packet splitter.
//!
//! Feeds arbitrary bytes through `marlin_klv::packets`.
//!
//! Contract: **no panic on any input**, and the items tile the buffer:
//! each one, a packet or a `KlvSplitError`, starts where the one before
//! it ended and covers at least one byte, and the last ends where the
//! buffer does. A `Truncated` is the last item or has a packet after it,
//! and a `NotAKey` never follows a `NotAKey`: each span is as long as its
//! rule makes it. A packet's bytes are its span of the buffer, and they are
//! its key, the octets of its outer length and its value. A packet with
//! the UAS Datalink key never fails `decode` for a fault the splitter
//! has already ruled out: `BadKey`, `Truncated` or `TrailingBytes`.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run klv_packets
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_klv::{KlvDecodeError, KlvSplitError, UAS_LS_KEY};

fuzz_target!(|data: &[u8]| {
    let mut next = 0;
    let mut before: Option<KlvSplitError> = None;
    for item in marlin_klv::packets(data) {
        match (&before, &item) {
            (Some(KlvSplitError::Truncated { .. }), Err(_)) => {
                panic!("a Truncated runs to the next whole packet")
            }
            (Some(KlvSplitError::NotAKey { .. }), Err(KlvSplitError::NotAKey { .. })) => {
                panic!("a NotAKey runs to the next place a key may begin")
            }
            _ => {}
        }
        before = item.as_ref().err().cloned();
        let (offset, len) = match &item {
            Ok(packet) => (packet.offset(), packet.as_bytes().len()),
            Err(err) => (err.offset(), err.count()),
        };
        assert_eq!(offset, next, "an item starts where the one before ended");
        assert!(len > 0, "an item covers at least one byte");
        next = offset + len;

        let Ok(packet) = item else {
            continue;
        };
        assert_eq!(packet.as_bytes(), &data[offset..next]);
        assert!(packet.as_bytes().starts_with(packet.key()));
        assert!(packet.as_bytes().ends_with(packet.value()));
        if packet.key() == &UAS_LS_KEY {
            assert!(
                !matches!(
                    marlin_klv::decode(packet.as_bytes()),
                    Err(KlvDecodeError::BadKey
                        | KlvDecodeError::Truncated { .. }
                        | KlvDecodeError::TrailingBytes { .. })
                ),
                "a yielded UAS packet is framed as decode frames it"
            );
        }
    }
    assert_eq!(next, data.len(), "the last item ends where the buffer does");
});
