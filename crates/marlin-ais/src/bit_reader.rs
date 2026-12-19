//! Bit-level reader for AIS message payloads.
//!
//! Reads fields of arbitrary width (1..=64 bits) from a densely-packed
//! byte buffer, MSB-first within each byte. Each individual byte holds
//! 8 bits of the stream; fields may span byte boundaries.
//!
//! The buffer layout is what [`crate::armor::decode`] produces: 6 bits
//! per source character, concatenated and packed into `Vec<u8>` from
//! the MSB end of the first byte down. `total_bits` tells the reader
//! how many leading bits of the buffer are valid (fill bits at the end
//! are padding the reader must not consume).
//!
//! Reading past the end yields **saturating zeros** — consistent with
//! this crate's panic-free contract (ADR-0007). The end is `total_bits`,
//! or the end of the buffer when it holds fewer bits than that. Callers
//! that need to detect underrun inspect [`BitReader::remaining`] before
//! a read. It counts to `total_bits`, so it does not see the end of a
//! buffer that holds fewer bits than that.
//!
//! [`BitReader::string`] is the one read whose result has no fixed
//! size, so it stops at the end in place of padding with zeros: no
//! count of characters allocates more than the payload has.

use alloc::string::String;

/// AIS 6-bit character table, ITU-R M.1371-6 §A7-3, Table 45.
///
/// Maps 6-bit values 0..=63 to printable ASCII. Downstream string
/// consumers typically trim trailing `@` and spaces — this table
/// returns them verbatim.
const AIS_CHARS: &[u8; 64] = b"@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_ !\"#$%&'()*+,-./0123456789:;<=>?";

/// Bits in one character of an AIS string.
const CHAR_BITS: usize = 6;

/// Cursor-based reader over a bit-packed AIS payload.
///
/// Construct with [`new`](Self::new); read with [`u`](Self::u),
/// [`i`](Self::i), [`b`](Self::b), or [`string`](Self::string); check
/// [`remaining`](Self::remaining) to detect underrun.
///
/// # Example
///
/// ```
/// use marlin_ais::BitReader;
///
/// // 16 bits: 1111_1111_0000_0001
/// let buf = [0xFF, 0x01];
/// let mut r = BitReader::new(&buf, 16);
/// assert_eq!(r.u(8), 0xFF);
/// assert_eq!(r.u(8), 0x01);
/// assert_eq!(r.remaining(), 0);
/// ```
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    bits: &'a [u8],
    total_bits: usize,
    cursor: usize,
}

impl<'a> BitReader<'a> {
    /// Create a reader over `bits` with `total_bits` of valid data.
    /// Bits past `total_bits` are padding and will not be returned.
    #[must_use]
    pub fn new(bits: &'a [u8], total_bits: usize) -> Self {
        Self {
            bits,
            total_bits,
            cursor: 0,
        }
    }

    /// Number of bits remaining between the cursor and `total_bits`. A
    /// buffer that holds fewer bits than `total_bits` ends a read earlier,
    /// and this count does not see that end.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.total_bits.saturating_sub(self.cursor)
    }

    /// Read `n` unsigned bits. `n` must be ≤ 64 (larger values are
    /// clamped). Reading past the end returns saturating zeros for the
    /// missing tail. The end is `total_bits` or the end of the buffer,
    /// whichever comes first.
    #[allow(clippy::indexing_slicing)] // bit_pos < end, and the end is within the buffer
    pub fn u(&mut self, n: usize) -> u64 {
        let n = n.min(64);
        // The bits of this read that come before the end. The rest of
        // the `n` are the zeros of a past-end read.
        let present = self.end().saturating_sub(self.cursor).min(n);
        let mut value: u64 = 0;
        for i in 0..present {
            let bit_pos = self.cursor.saturating_add(i);
            let byte = self.bits[bit_pos / 8];
            let bit_in_byte = 7 - (bit_pos % 8);
            value = (value << 1) | u64::from((byte >> bit_in_byte) & 1);
        }
        // Zeros for the bits past the end. A read with no bit before
        // the end is zero already, and its shift would be by the whole
        // width of a `u64` when `n` is 64, which overflows.
        if present > 0 {
            value <<= n.saturating_sub(present);
        }
        self.cursor = self.cursor.saturating_add(n);
        value
    }

    /// Read `n` signed bits as two's-complement at field width.
    /// `n` must be ≥ 1 (0 returns 0) and ≤ 64.
    ///
    /// The AIS spec often uses arbitrary widths (27-bit latitude,
    /// 28-bit longitude, 8-bit rate-of-turn with a signed range) and
    /// sign-extends within that width, not within a byte boundary.
    pub fn i(&mut self, n: usize) -> i64 {
        let n = n.min(64);
        if n == 0 {
            return 0;
        }
        let u_val = self.u(n);
        let sign_bit = 1u64 << (n.saturating_sub(1));
        if u_val & sign_bit == 0 {
            // Non-negative — top bits are already zero.
            #[allow(clippy::cast_possible_wrap)] // top bit clear, fits i64
            {
                u_val as i64
            }
        } else {
            // Negative — two's-complement extension.
            // Full-width negative: u_val has bit (n-1) set; the true
            // value is u_val - 2^n. For n < 64 this fits in i64;
            // for n == 64 the value is already in i64's range when
            // interpreted as wrapping.
            let two_n: u64 = if n == 64 { 0 } else { 1u64 << n };
            // wrapping_sub handles the n==64 case (two_n=0 wraps).
            #[allow(clippy::cast_possible_wrap)] // intentional two's-complement
            {
                (u_val.wrapping_sub(two_n)) as i64
            }
        }
    }

    /// Read a single bit.
    pub fn b(&mut self) -> bool {
        self.u(1) != 0
    }

    /// Read `chars` × 6 bits and decode as AIS 6-bit ASCII per
    /// ITU-R M.1371-6 Table 45.
    ///
    /// Trailing `@` padding is **not** trimmed — callers that want
    /// clean ship names or destinations should trim `@` and spaces
    /// themselves.
    ///
    /// The string stops at the end of the payload: it has a character
    /// for each 6-bit group that starts before the end, so it is
    /// shorter than `chars` when the payload is. A group the end cuts
    /// is read with zeros for its missing bits. The end is `total_bits`
    /// or the end of the buffer, whichever comes first. The cursor
    /// advances by `chars` × 6 bits whatever the string holds, as it
    /// does for the other reads. No `chars` allocates more than the
    /// payload has characters.
    #[allow(clippy::indexing_slicing)] // idx < 64 guaranteed by the 0x3F mask
    pub fn string(&mut self, chars: usize) -> String {
        let start = self.cursor;
        let end = self.end();
        let chars_present = end.saturating_sub(start).div_ceil(CHAR_BITS).min(chars);
        let mut out = String::with_capacity(chars_present);
        for _ in 0..chars_present {
            // A 6-bit read returns 0..=63; fits losslessly in any usize.
            let idx = (self.u(CHAR_BITS) & 0x3F) as usize;
            out.push(AIS_CHARS[idx] as char);
        }
        self.cursor = start.saturating_add(chars.saturating_mul(CHAR_BITS));
        out
    }

    /// Where the bits end: `total_bits`, or the end of the buffer when
    /// it holds fewer bits than that.
    fn end(&self) -> usize {
        self.total_bits.min(self.bits.len().saturating_mul(8))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------
    // Unsigned reads across widths
    // -----------------------------------------------------------------

    #[test]
    fn u1_reads_single_bits_msb_first() {
        // 1010_1010 = 0xAA
        let buf = [0xAA];
        let mut r = BitReader::new(&buf, 8);
        assert_eq!(r.u(1), 1);
        assert_eq!(r.u(1), 0);
        assert_eq!(r.u(1), 1);
        assert_eq!(r.u(1), 0);
    }

    #[test]
    fn u6_reads_within_a_byte() {
        // 1010_1100 = 0xAC — top 6 bits are 101011 = 43.
        let buf = [0xAC];
        let mut r = BitReader::new(&buf, 8);
        assert_eq!(r.u(6), 43);
    }

    #[test]
    fn u8_reads_full_byte() {
        let buf = [0xFF];
        let mut r = BitReader::new(&buf, 8);
        assert_eq!(r.u(8), 0xFF);
    }

    #[test]
    fn u16_spans_byte_boundary() {
        let buf = [0x12, 0x34];
        let mut r = BitReader::new(&buf, 16);
        assert_eq!(r.u(16), 0x1234);
    }

    #[test]
    fn u30_spans_multiple_bytes_with_trailing_bits() {
        // 30 bits starting from MSB of a 4-byte buffer:
        // 0x12345678 = 0001_0010_0011_0100_0101_0110_0111_1000
        // Top 30 bits = 0001_0010_0011_0100_0101_0110_0111_10 = 0x048D159E
        let buf = [0x12, 0x34, 0x56, 0x78];
        let mut r = BitReader::new(&buf, 32);
        assert_eq!(r.u(30), 0x048D_159E);
        // Two bits remain: 00.
        assert_eq!(r.u(2), 0);
    }

    #[test]
    fn u32_reads_exactly_four_bytes() {
        let buf = [0xDE, 0xAD, 0xBE, 0xEF];
        let mut r = BitReader::new(&buf, 32);
        assert_eq!(r.u(32), 0xDEAD_BEEF);
    }

    #[test]
    fn u64_reads_eight_bytes() {
        let buf = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];
        let mut r = BitReader::new(&buf, 64);
        assert_eq!(r.u(64), 0x0123_4567_89AB_CDEF);
    }

    // -----------------------------------------------------------------
    // Signed reads — the single most error-prone area
    // -----------------------------------------------------------------

    #[test]
    fn i8_positive_zero_and_negative() {
        // 127 = 0x7F, 0 = 0x00, -128 = 0x80
        let buf = [0x7F, 0x00, 0x80];
        let mut r = BitReader::new(&buf, 24);
        assert_eq!(r.i(8), 127);
        assert_eq!(r.i(8), 0);
        assert_eq!(r.i(8), -128);
    }

    #[test]
    fn i27_latitude_sign_handling() {
        // 27-bit latitude: AIS sentinel for "not available" is 0x3412140
        // (decimal 54_600_000 ≡ 91°). For negative values, bit 26 is set.
        //
        // Pick a known negative: -45_000 in 27-bit two's complement.
        // -45_000 mod 2^27 = 2^27 - 45_000 = 134_172_728 = 0x07FF_5038
        // Pack that into 27 MSB-first bits of a 4-byte buffer.
        let val: u32 = 0x07FF_5038;
        // Shift into the top 27 bits of a 32-bit word.
        let packed = val << 5;
        let buf = packed.to_be_bytes();
        let mut r = BitReader::new(&buf, 27);
        assert_eq!(r.i(27), -45_000);
    }

    #[test]
    fn i28_longitude_sign_handling() {
        // Positive: 11° in 1/10000-minute units = 11 × 600_000 = 6_600_000.
        // 6_600_000 = 0x0064_B540.
        let val: u32 = 0x0064_B540;
        let packed = val << 4; // top 28 bits
        let buf = packed.to_be_bytes();
        let mut r = BitReader::new(&buf, 28);
        assert_eq!(r.i(28), 6_600_000);
    }

    #[test]
    fn i_at_signed_minimum_for_width() {
        // 8-bit minimum: -128.
        // 16-bit minimum: -32768.
        let buf = [0x80, 0x80, 0x00];
        let mut r = BitReader::new(&buf, 24);
        assert_eq!(r.i(8), -128);
        assert_eq!(r.i(16), -32_768);
    }

    #[test]
    fn i_at_signed_maximum_for_width() {
        // 8-bit max: 127. 16-bit max: 32_767.
        let buf = [0x7F, 0x7F, 0xFF];
        let mut r = BitReader::new(&buf, 24);
        assert_eq!(r.i(8), 127);
        assert_eq!(r.i(16), 32_767);
    }

    // -----------------------------------------------------------------
    // Single bit
    // -----------------------------------------------------------------

    #[test]
    fn b_reads_single_bits() {
        let buf = [0b1010_0000];
        let mut r = BitReader::new(&buf, 8);
        assert!(r.b());
        assert!(!r.b());
        assert!(r.b());
        assert!(!r.b());
    }

    // -----------------------------------------------------------------
    // AIS 6-bit ASCII string
    // -----------------------------------------------------------------

    #[test]
    fn string_decodes_six_bit_ais_chars() {
        // Pack 6-bit values [1, 2, 20, 32] which map to ['A', 'B', 'T', ' '].
        // Concatenated MSB-first: 000001 000010 010100 100000
        // Byte 0 (bits 0-7):   0000 0100 = 0x04   (val 1's 6 bits + top 2 of val 2)
        // Byte 1 (bits 8-15):  0010 0101 = 0x25   (low 4 of val 2 + top 4 of val 20)
        // Byte 2 (bits 16-23): 0010 0000 = 0x20   (low 2 of val 20 + val 32)
        let buf = [0x04, 0x25, 0x20];
        let mut r = BitReader::new(&buf, 24);
        let s = r.string(4);
        assert_eq!(s, "ABT ");
    }

    #[test]
    fn string_returns_at_padding_verbatim() {
        // 6-bit value 0 maps to '@' — the canonical AIS padding char.
        let buf = [0x00, 0x00, 0x00];
        let mut r = BitReader::new(&buf, 24);
        assert_eq!(r.string(4), "@@@@");
    }

    // -----------------------------------------------------------------
    // A string stops at the end of the payload
    // -----------------------------------------------------------------

    #[test]
    fn string_with_a_huge_count_returns_the_characters_the_payload_has() {
        // 24 bits: "ABT ", as in string_decodes_six_bit_ais_chars.
        let buf = [0x04, 0x25, 0x20];
        let mut r = BitReader::new(&buf, 24);
        assert_eq!(r.string(usize::MAX), "ABT ");
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn string_past_the_end_is_shorter_than_the_count() {
        // 12 bits: 000001 000010 = "AB". Four characters are asked for
        // and two start before the end.
        let buf = [0x04, 0x20];
        let mut r = BitReader::new(&buf, 12);
        assert_eq!(r.string(4), "AB");
        assert_eq!(r.remaining(), 0);
        assert_eq!(r.u(6), 0);
    }

    #[test]
    fn string_past_the_end_starts_at_the_cursor() {
        // 24 bits, "ABT ". Twelve are read first, so two characters
        // start between the cursor and the end.
        let buf = [0x04, 0x25, 0x20];
        let mut r = BitReader::new(&buf, 24);
        let _ = r.u(12);
        assert_eq!(r.string(4), "T ");
    }

    #[test]
    fn string_saturates_the_cursor_on_a_count_that_overflows_it() {
        // 600 bits are declared over a 24-bit buffer, so `remaining()`
        // shows where the cursor is. Six times this count is 3 past
        // `usize::MAX`: a cursor that wrapped would be at 2 and leave
        // 598.
        let buf = [0x04, 0x25, 0x20];
        let mut r = BitReader::new(&buf, 600);
        assert_eq!(r.string(usize::MAX / 6 + 1), "ABT ");
        assert_eq!(r.remaining(), 0);
        // The cursor is at `usize::MAX` and one more character is 6
        // past it.
        assert_eq!(r.string(1), "");
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn string_keeps_a_character_cut_by_the_end() {
        // 10 bits: 000001 1000. The second character has four of its
        // six bits; zero-filled it is 100000 = 32, a space.
        let buf = [0x06, 0x00];
        let mut r = BitReader::new(&buf, 10);
        assert_eq!(r.string(3), "A ");
    }

    #[test]
    fn string_stops_at_a_buffer_shorter_than_total_bits() {
        // The buffer holds 24 bits, "ABT ", and 600 are declared.
        let buf = [0x04, 0x25, 0x20];
        let mut r = BitReader::new(&buf, 600);
        assert_eq!(r.string(100), "ABT ");
    }

    #[test]
    fn string_padded_with_at_equals_the_six_bit_reads() {
        // What `string` leaves out is what a past-end read gives: zero
        // bits, which are '@'. The cursor ends where the reads end; a
        // declared length past the buffer (48 over 32 bits) shows it in
        // `remaining()`.
        let buf = [0x04, 0x25, 0x20, 0xFF];
        for total_bits in [0, 5, 6, 10, 24, 32, 48] {
            for chars in 0..10 {
                let mut by_string = BitReader::new(&buf, total_bits);
                let mut by_reads = BitReader::new(&buf, total_bits);

                let mut padded = by_string.string(chars);
                while padded.len() < chars {
                    padded.push('@');
                }
                let expected: String = (0..chars)
                    .map(|_| AIS_CHARS[(by_reads.u(6) & 0x3F) as usize] as char)
                    .collect();

                assert_eq!(padded, expected, "total_bits={total_bits} chars={chars}");
                assert_eq!(by_string.remaining(), by_reads.remaining());
            }
        }
    }

    // -----------------------------------------------------------------
    // Past-end behaviour: saturating zero (ADR-0007)
    // -----------------------------------------------------------------

    #[test]
    fn reads_past_end_saturate_to_zero() {
        let buf = [0xFF];
        let mut r = BitReader::new(&buf, 8);
        // Consume all 8 bits.
        assert_eq!(r.u(8), 0xFF);
        assert_eq!(r.remaining(), 0);
        // Now read past the end — should be zero.
        assert_eq!(r.u(8), 0);
        assert_eq!(r.i(8), 0);
    }

    #[test]
    fn partial_read_past_end_fills_with_zeros() {
        // 12 bits available, read 16. Last 4 bits should be zero.
        let buf = [0xFF, 0xF0];
        let mut r = BitReader::new(&buf, 12);
        // 0xFFF followed by 4 zero bits = 0xFFF0
        assert_eq!(r.u(16), 0xFFF0);
    }

    // -----------------------------------------------------------------
    // A 64-bit read at the end: one that starts at or past it is all
    // zeros, and one that starts a bit before it has that bit on top
    // -----------------------------------------------------------------

    #[test]
    fn a_64_bit_read_over_an_empty_buffer_is_zero() {
        let mut unsigned = BitReader::new(&[], 0);
        assert_eq!(unsigned.u(64), 0);
        // The cursor advances by the width, as it does before the end:
        // 100 bits are declared over no buffer, and 36 remain.
        let mut signed = BitReader::new(&[], 100);
        assert_eq!(signed.i(64), 0);
        assert_eq!(signed.remaining(), 36);
    }

    #[test]
    fn a_64_bit_read_that_starts_at_total_bits_is_zero() {
        // The buffer has 16 bits and 8 are declared, so the bits a
        // read must not return are ones.
        let buf = [0xFF, 0xFF];
        let mut unsigned = BitReader::new(&buf, 8);
        assert_eq!(unsigned.u(8), 0xFF);
        assert_eq!(unsigned.u(64), 0);

        let mut signed = BitReader::new(&buf, 8);
        assert_eq!(signed.u(8), 0xFF);
        assert_eq!(signed.i(64), 0);
    }

    #[test]
    fn a_64_bit_read_that_starts_at_the_end_of_a_short_buffer_is_zero() {
        // 600 bits are declared and the buffer holds 8.
        let buf = [0xFF];
        let mut unsigned = BitReader::new(&buf, 600);
        assert_eq!(unsigned.u(8), 0xFF);
        assert_eq!(unsigned.u(64), 0);
        assert_eq!(unsigned.remaining(), 600 - 72);

        let mut signed = BitReader::new(&buf, 600);
        assert_eq!(signed.u(8), 0xFF);
        assert_eq!(signed.i(64), 0);
    }

    #[test]
    fn a_read_wider_than_64_bits_past_the_end_is_zero() {
        // The width is clamped to 64, so this is the 64-bit read, and
        // the cursor advances by 64: 100 are declared and 36 remain.
        let mut r = BitReader::new(&[], 100);
        assert_eq!(r.u(65), 0);
        assert_eq!(r.remaining(), 36);
    }

    #[test]
    fn a_64_bit_read_with_one_bit_left_has_it_as_its_top_bit() {
        // 1111_1111: seven bits are read first, and the last one is
        // followed by 63 zeros.
        let buf = [0xFF];
        let mut unsigned = BitReader::new(&buf, 8);
        let _ = unsigned.u(7);
        assert_eq!(unsigned.u(64), 1 << 63);

        let mut signed = BitReader::new(&buf, 8);
        let _ = signed.u(7);
        assert_eq!(signed.i(64), i64::MIN);
    }

    // -----------------------------------------------------------------
    // remaining() tracks the cursor
    // -----------------------------------------------------------------

    #[test]
    fn remaining_decreases_with_reads() {
        let buf = [0x00, 0x00];
        let mut r = BitReader::new(&buf, 16);
        assert_eq!(r.remaining(), 16);
        r.u(3);
        assert_eq!(r.remaining(), 13);
        r.u(10);
        assert_eq!(r.remaining(), 3);
        r.u(3);
        assert_eq!(r.remaining(), 0);
    }

    // -----------------------------------------------------------------
    // n=0 returns 0 without advancing
    // -----------------------------------------------------------------

    #[test]
    fn zero_width_read_returns_zero_and_does_not_advance() {
        let buf = [0xFF];
        let mut r = BitReader::new(&buf, 8);
        assert_eq!(r.u(0), 0);
        assert_eq!(r.i(0), 0);
        assert_eq!(r.remaining(), 8);
    }
}
