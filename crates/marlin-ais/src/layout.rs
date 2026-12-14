//! The payload length of each typed message and the length policy.
//!
//! A [`Layout`] is the `floor..=ceiling` bit range a message type's
//! decoder expects. [`fit`] compares a payload with it under the caller's
//! [`AisDecodeOptions`] and says whether the message decodes as received,
//! decodes from a zero-padded copy, or fails. The per-type choices and
//! their sources are in ADR-0035.

use crate::{
    AisCorrection, AisDecodeOptions, AisError, LongPayload, ShortPayload,
    AID_TO_NAVIGATION_REPORT_BITS, BASE_STATION_REPORT_BITS, EXTENDED_POSITION_REPORT_B_BITS,
    LONG_RANGE_POSITION_REPORT_BITS, POSITION_REPORT_A_BITS, POSITION_REPORT_B_BITS,
    SAR_AIRCRAFT_POSITION_REPORT_BITS, STATIC_DATA_B_24A_BITS, STATIC_DATA_B_24B_BITS,
    STATIC_VOYAGE_A_BITS,
};

/// Bits of message type, repeat indicator and MMSI: the shortest payload
/// padding may start from.
pub(crate) const IDENTITY_BITS: usize = 38;

/// [`IDENTITY_BITS`] plus the 2-bit Type 24 part number, which decides
/// the layout of a Type 24.
pub(crate) const TYPE_24_IDENTITY_BITS: usize = 40;

/// Type 5 ceiling: Table 50 ends with the DTE bit and one spare bit.
const STATIC_VOYAGE_A_CEILING_BITS: usize = 424;

/// Type 21 ceiling: the 272-bit fixed part, a 14-character name extension
/// (84 bits) and 4 spare bits to the byte boundary (Table 71).
const AID_TO_NAVIGATION_REPORT_CEILING_BITS: usize = 360;

/// Type 24 Part A ceiling. Table 76 gives 160 bits; transmitters send the
/// one-slot length of 168 too, and libais accepts both.
const STATIC_DATA_B_24A_CEILING_BITS: usize = 168;

/// The bit range a message type's decoder expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    /// The shortest payload, in bits, that decodes as received.
    pub(crate) floor: usize,
    /// The longest payload, in bits, whose every bit the layout defines.
    pub(crate) ceiling: usize,
    /// The shortest payload, in bits, that padding may start from.
    pub(crate) identity: usize,
}

impl Layout {
    const fn fixed(bits: usize) -> Self {
        Self {
            floor: bits,
            ceiling: bits,
            identity: IDENTITY_BITS,
        }
    }

    const fn range(floor: usize, ceiling: usize) -> Self {
        Self {
            floor,
            ceiling,
            identity: IDENTITY_BITS,
        }
    }

    /// The layout of a typed message type other than 24, or `None` for a
    /// type the crate does not decode.
    pub(crate) const fn of(msg_type: u8) -> Option<Self> {
        Some(match msg_type {
            1..=3 => Self::fixed(POSITION_REPORT_A_BITS),
            4 | 11 => Self::fixed(BASE_STATION_REPORT_BITS),
            5 => Self::range(STATIC_VOYAGE_A_BITS, STATIC_VOYAGE_A_CEILING_BITS),
            9 => Self::fixed(SAR_AIRCRAFT_POSITION_REPORT_BITS),
            18 => Self::fixed(POSITION_REPORT_B_BITS),
            19 => Self::fixed(EXTENDED_POSITION_REPORT_B_BITS),
            21 => Self::range(
                AID_TO_NAVIGATION_REPORT_BITS,
                AID_TO_NAVIGATION_REPORT_CEILING_BITS,
            ),
            27 => Self::fixed(LONG_RANGE_POSITION_REPORT_BITS),
            _ => return None,
        })
    }

    /// The layout of a Type 24 before its part number is read. Only its
    /// floor, Part A's and the lower of the two parts, is checked.
    pub(crate) const TYPE_24: Self = Self {
        floor: STATIC_DATA_B_24A_BITS,
        ceiling: STATIC_DATA_B_24B_BITS,
        identity: TYPE_24_IDENTITY_BITS,
    };

    /// The layout of a Type 24 part, or `None` for a reserved part code.
    pub(crate) const fn of_type_24_part(part: u64) -> Option<Self> {
        let (floor, ceiling) = match part {
            0 => (STATIC_DATA_B_24A_BITS, STATIC_DATA_B_24A_CEILING_BITS),
            1 => (STATIC_DATA_B_24B_BITS, STATIC_DATA_B_24B_BITS),
            _ => return None,
        };
        Some(Self {
            floor,
            ceiling,
            identity: TYPE_24_IDENTITY_BITS,
        })
    }

    /// The correction a payload of `total_bits` needs under `options`:
    /// `None` when it decodes as received. `msg_type` is the type the
    /// layout belongs to; an error names it.
    ///
    /// # Errors
    ///
    /// [`AisError::PayloadBelowFloor`] for a payload below the floor that
    /// the short policy does not pad, and
    /// [`AisError::PayloadAboveCeiling`] for a payload above the ceiling
    /// under [`LongPayload::Reject`].
    #[inline]
    pub(crate) fn fit(
        self,
        msg_type: u8,
        total_bits: usize,
        options: &AisDecodeOptions,
    ) -> Result<Option<AisCorrection>, AisError> {
        if self.floor <= total_bits && total_bits <= self.ceiling {
            return Ok(None);
        }
        self.fit_outside(msg_type, total_bits, options)
    }

    /// [`fit`](Self::fit) for a payload outside the layout, the rare case.
    #[cold]
    #[inline(never)]
    fn fit_outside(
        self,
        msg_type: u8,
        total_bits: usize,
        options: &AisDecodeOptions,
    ) -> Result<Option<AisCorrection>, AisError> {
        if total_bits < self.floor {
            return self.fit_floor(msg_type, total_bits, options);
        }
        match options.long_payload {
            LongPayload::Accept => Ok(Some(AisCorrection::IgnoredTrailing {
                ceiling_bits: self.ceiling,
                total_bits,
            })),
            LongPayload::Reject => Err(AisError::PayloadAboveCeiling {
                msg_type,
                ceiling_bits: saturate_u16(self.ceiling),
                total_bits: saturate_u16(total_bits),
            }),
        }
    }

    /// [`fit`](Self::fit) for the floor alone: the ceiling is not checked.
    ///
    /// # Errors
    ///
    /// [`AisError::PayloadBelowFloor`] for a payload below the floor that
    /// the short policy does not pad.
    pub(crate) fn fit_floor(
        self,
        msg_type: u8,
        total_bits: usize,
        options: &AisDecodeOptions,
    ) -> Result<Option<AisCorrection>, AisError> {
        if total_bits >= self.floor {
            return Ok(None);
        }
        let below_floor = AisError::PayloadBelowFloor {
            msg_type,
            floor_bits: saturate_u16(self.floor),
            total_bits: saturate_u16(total_bits),
        };
        let ShortPayload::Pad { max_bits } = options.short_payload else {
            return Err(below_floor);
        };
        if total_bits < self.identity || self.floor - total_bits > max_bits {
            return Err(below_floor);
        }
        Ok(Some(AisCorrection::PaddedShort {
            floor_bits: self.floor,
            total_bits,
        }))
    }
}

/// Bytes of the largest floor, Type 5's 420 bits: the size of the stack
/// buffer a padded payload is copied into.
pub(crate) const PADDED_BYTES: usize = STATIC_VOYAGE_A_BITS.div_ceil(8);

/// A zero-padded copy of a short payload, on the stack.
pub(crate) struct Padded {
    bytes: [u8; PADDED_BYTES],
    len: usize,
}

impl Padded {
    /// Copy the first `total_bits` bits of `bits` into a buffer of
    /// `floor_bits` bits, every bit past `total_bits` zero.
    ///
    /// `None` when `floor_bits` exceeds the buffer, which no layout does.
    pub(crate) fn new(bits: &[u8], total_bits: usize, floor_bits: usize) -> Option<Self> {
        let len = floor_bits.div_ceil(8);
        if len > PADDED_BYTES {
            return None;
        }
        let mut bytes = [0u8; PADDED_BYTES];
        let copied = total_bits.div_ceil(8).min(bits.len());
        bytes
            .get_mut(..copied)?
            .copy_from_slice(bits.get(..copied)?);
        let partial = total_bits % 8;
        if partial != 0 {
            if let Some(last) = bytes.get_mut(total_bits / 8) {
                *last &= 0xFF << (8 - partial);
            }
        }
        Some(Self { bytes, len })
    }

    /// The padded buffer.
    pub(crate) fn bits(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&self.bytes)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// A bit count as the `u16` an [`AisError`] carries, saturating.
pub(crate) fn saturate_u16(bits: usize) -> u16 {
    u16::try_from(bits).unwrap_or(u16::MAX)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    const PAD_6: AisDecodeOptions = AisDecodeOptions {
        short_payload: ShortPayload::Pad { max_bits: 6 },
        long_payload: LongPayload::Accept,
    };

    #[test]
    fn every_floor_fits_the_pad_buffer() {
        for msg_type in 0..64 {
            if let Some(layout) = Layout::of(msg_type) {
                assert!(layout.floor.div_ceil(8) <= PADDED_BYTES, "type {msg_type}");
                assert!(layout.floor <= layout.ceiling);
            }
        }
        for part in 0..2 {
            let layout = Layout::of_type_24_part(part).unwrap();
            assert!(layout.floor.div_ceil(8) <= PADDED_BYTES);
        }
    }

    #[test]
    fn fixed_layout_inside_range_needs_no_correction() {
        let layout = Layout::fixed(168);
        assert_eq!(layout.fit(18, 168, &AisDecodeOptions::default()), Ok(None));
        assert_eq!(layout.fit(18, 168, &PAD_6), Ok(None));
    }

    #[test]
    fn pad_never_starts_below_the_identity_bits() {
        let layout = Layout::fixed(40);
        let pad_all = AisDecodeOptions::default().with_short_payload(ShortPayload::Pad {
            max_bits: usize::MAX,
        });
        assert_eq!(
            layout.fit(18, 37, &pad_all),
            Err(AisError::PayloadBelowFloor {
                msg_type: 18,
                floor_bits: 40,
                total_bits: 37
            })
        );
        assert_eq!(
            layout.fit(18, 38, &pad_all),
            Ok(Some(AisCorrection::PaddedShort {
                floor_bits: 40,
                total_bits: 38
            }))
        );
    }

    #[test]
    fn padded_copy_zeroes_bits_past_the_payload() {
        // 12 valid bits of all ones, followed by stray ones in the buffer.
        let padded = Padded::new(&[0xFF, 0xFF, 0xFF], 12, 24).unwrap();
        assert_eq!(padded.bits(), &[0xFF, 0xF0, 0x00]);
    }

    #[test]
    fn padded_copy_of_a_short_buffer_reads_zeros() {
        let padded = Padded::new(&[0xAB], 16, 24).unwrap();
        assert_eq!(padded.bits(), &[0xAB, 0x00, 0x00]);
    }
}
