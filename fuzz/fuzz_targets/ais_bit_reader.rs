//! Fuzz target for [`BitReader`].
//!
//! Interprets the fuzz input as a combined data-buffer + operation
//! stream:
//!
//! 1. First byte sets the declared `total_bits` (×8 multiplier, so
//!    0..=2040 bits — big enough for all real AIS messages).
//! 2. Remaining bytes double as both the packed bit buffer and an
//!    op-code stream, read two bytes at a time: the first modulo 5
//!    selects the operation (`u`/`i`/`b`/`string`/`skip`), and the
//!    second is a width, a string length or a count of bits to skip,
//!    0..=255, which `b` does not use. A last byte without a pair is
//!    part of the buffer and runs no operation.
//!
//! Contract: **no panic on any input.** A `u` or an `i` that starts at
//! or past the end must return zero, and a string must stop at the end
//! (per the `BitReader` docs). The end is the declared `total_bits`, or
//! the end of the buffer when it holds fewer bits than that. A width is
//! a whole byte so that the target reads 64 bits and more than 64,
//! which `BitReader` clamps to 64, and skips more than 64, which it
//! does not clamp. After every operation `position()` must be where
//! the operation puts the cursor, and `remaining()` the bits from
//! there to `total_bits`.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run ais_bit_reader
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_ais::BitReader;

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let total_bits = usize::from(data[0]) * 8;
    let ops = &data[1..];
    // Where the bits end: the declared length, or the end of the
    // buffer when it holds fewer bits than that.
    let end = total_bits.min(ops.len() * 8);

    // `ops` doubles as the packed bit buffer. The declared total_bits
    // may exceed the slice length × 8 — the saturating-zero contract
    // means BitReader must handle that case cleanly.
    let mut reader = BitReader::new(ops, total_bits);
    // Where each operation must leave the cursor. It saturates, as
    // the cursor of the reader does.
    let mut cursor: usize = 0;

    for &[op_byte, width_byte] in ops.as_chunks::<2>().0 {
        let op = op_byte % 5;
        let width = usize::from(width_byte);
        // A read that starts at or past the end has no bit to return,
        // whatever its width.
        let starts_at_or_past_end = reader.position() >= end;
        match op {
            0 => {
                // Unsigned read; BitReader clamps width internally.
                let value = reader.u(width);
                assert!(
                    !starts_at_or_past_end || value == 0,
                    "u({width}) past the end gave {value}"
                );
                cursor = cursor.saturating_add(width.min(64));
            }
            1 => {
                // Signed read.
                let value = reader.i(width);
                assert!(
                    !starts_at_or_past_end || value == 0,
                    "i({width}) past the end gave {value}"
                );
                cursor = cursor.saturating_add(width.min(64));
            }
            2 => {
                // Single bit.
                let _ = reader.b();
                cursor = cursor.saturating_add(1);
            }
            3 => {
                // String read; it stops at the end of the payload.
                let _ = reader.string(width);
                cursor = cursor.saturating_add(width * 6);
            }
            4 => {
                // A skip moves by the whole count, with no clamp to 64
                // and no stop at the end.
                reader.skip(width);
                cursor = cursor.saturating_add(width);
            }
            _ => unreachable!(),
        }
        assert_eq!(reader.position(), cursor, "after op {op} of {width}");
        assert_eq!(
            reader.remaining(),
            total_bits.saturating_sub(cursor),
            "after op {op} of {width}"
        );
    }
});
