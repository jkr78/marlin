//! Split a buffer into its packets. Reads the key and the outer length of each one
//! and no item, so it frames a packet of any set.

use core::iter::FusedIterator;

use crate::ber::ber_decode_len;
use crate::error::{KlvDecodeError, KlvSplitError};

/// The four bytes every key begins with (SMPTE ST 336).
const KEY_PREFIX: [u8; 4] = [0x06, 0x0E, 0x2B, 0x34];

/// One packet of a buffer, as [`packets`] yields it: the 16-byte key, the outer
/// length, and the value that length covers. The value is not read, so the packet
/// may be of any set, and nothing says that [`decode`](crate::decode) accepts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    key: &'a [u8; 16],
    bytes: &'a [u8],
    value: &'a [u8],
    offset: usize,
}

impl<'a> Packet<'a> {
    /// The 16-byte key. It is [`UAS_LS_KEY`](crate::UAS_LS_KEY) for a packet that
    /// [`decode`](crate::decode) takes.
    #[must_use]
    pub fn key(&self) -> &'a [u8; 16] {
        self.key
    }

    /// The bytes the outer length covers, unread: for a local set, its items.
    #[must_use]
    pub fn value(&self) -> &'a [u8] {
        self.value
    }

    /// The whole packet: the key, the outer length and the value. This is the
    /// input [`decode`](crate::decode) takes.
    #[must_use]
    pub fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Byte offset of the packet's first byte in the buffer given to [`packets`].
    /// An offset in a [`KlvDecodeError`] counts from here.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }
}

/// The packets of a buffer, in the order they lie in it. Built by [`packets`],
/// which states what it yields.
#[derive(Clone, Debug)]
#[must_use = "iterators are lazy and do nothing unless consumed"]
pub struct Packets<'a> {
    input: &'a [u8],
    offset: usize,
}

impl<'a> Iterator for Packets<'a> {
    type Item = Result<Packet<'a>, KlvSplitError>;

    fn next(&mut self) -> Option<Self::Item> {
        let offset = self.offset;
        if offset >= self.input.len() {
            return None;
        }
        let unframed = match frame_at(self.input, offset) {
            Ok(packet) => {
                self.offset = offset + packet.bytes.len();
                return Some(Ok(packet));
            }
            Err(unframed) => unframed,
        };
        // Bytes that are not a key give up one byte. A key with an unusable length
        // gives up its prefix, and the scan reads on from the bytes after it.
        let after_prefix = offset + KEY_PREFIX.len();
        self.offset = match unframed {
            Unframed::NotAKey => next_candidate(self.input, offset + 1),
            Unframed::LengthOverflow => next_candidate(self.input, after_prefix),
            // More input may complete this packet, so only a whole packet ends its
            // span: a caller that reads in chunks carries the span over.
            Unframed::Truncated => next_packet(self.input, after_prefix),
        };
        let count = self.offset - offset;
        Some(Err(match unframed {
            Unframed::NotAKey => KlvSplitError::NotAKey { offset, count },
            Unframed::Truncated => KlvSplitError::Truncated { offset, count },
            Unframed::LengthOverflow => KlvSplitError::LengthOverflow { offset, count },
        }))
    }
}

impl FusedIterator for Packets<'_> {}

/// Why the bytes at an offset are not a packet.
enum Unframed {
    NotAKey,
    Truncated,
    LengthOverflow,
}

/// Split `input` into its packets: a step before [`decode`](crate::decode), which
/// takes exactly one. One unit of the transport may hold several back to back: a
/// PES payload under SMPTE RP 217, or a file of recorded metadata.
///
/// It reads the key and the outer length of each packet and no item. So it yields
/// every packet whatever its key, and a packet that fails `decode` does not lose
/// the ones after it. A caller keeps the packets whose key is
/// [`UAS_LS_KEY`](crate::UAS_LS_KEY) and decodes each from
/// [`Packet::as_bytes`].
///
/// A key is recognized by its first four bytes, `06 0E 2B 34`. Bytes that cannot
/// be framed as a packet are yielded as one [`KlvSplitError`] that covers them,
/// and the walk goes on after them:
///
/// - Bytes that do not begin with those four are
///   [`NotAKey`](KlvSplitError::NotAKey). The scan for the next key starts at
///   the byte after the first of them, and the span ends where a key may begin.
/// - A key whose outer length no `usize` holds is
///   [`LengthOverflow`](KlvSplitError::LengthOverflow). The scan starts after the
///   four bytes of that key, and the span ends where a key may begin.
/// - A key that the buffer ends before the end of is
///   [`Truncated`](KlvSplitError::Truncated): the buffer ends inside its 16 bytes,
///   inside the octets of its outer length, or before the end that length
///   declares. The packet is cut short or its outer length is wrong, and nothing
///   here tells which. The scan starts after the four bytes of that key, and the
///   span ends at the next whole packet, or where the buffer ends when there is
///   none: a key in it that does not frame a whole packet is part of the span.
/// - A buffer that ends partway through the four bytes may hold the start of a
///   key, so those bytes are `Truncated`.
///
/// The items tile the buffer: each starts where the one before it ended, and the
/// last ends where the buffer does. An empty buffer yields nothing.
///
/// Two things it cannot see, because it reads no item. An outer length that is
/// too large and still ends inside the buffer takes the packets after it into
/// one packet, which then fails `decode`. And a value may hold a whole packet of
/// its own: a universal set holds the 16-byte keys of its items, and an ST 0601
/// set may nest the ST 0102 security set, whose Item Designator ID is a 16-byte
/// key. A scan that starts inside such a packet yields what it finds there, and
/// one starts there when the packet's outer length is wrong or the buffer ends
/// before the packet does.
///
/// ```
/// use marlin_klv::{decode, encode, packets, St0601, UAS_LS_KEY};
///
/// let mut buffer = Vec::new();
/// encode(&St0601::new(1_700_000_000_000_000), &mut buffer)?;
/// encode(&St0601::new(1_700_000_000_040_000), &mut buffer)?;
///
/// let mut timestamps = Vec::new();
/// for item in packets(&buffer) {
///     match item {
///         Ok(packet) if packet.key() == &UAS_LS_KEY => {
///             timestamps.push(decode(packet.as_bytes())?.timestamp_us);
///         }
///         // A packet of another set.
///         Ok(_) => {}
///         // Bytes that are not a packet. The walk goes on after them.
///         Err(unframed) => eprintln!("{unframed}"),
///     }
/// }
/// assert_eq!(timestamps, [1_700_000_000_000_000, 1_700_000_000_040_000]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Reading in chunks
///
/// The walk past a `Truncated` is for a buffer that gets no more input. A caller
/// that reads a stream in chunks stops at the first `Truncated` and carries the
/// bytes from its `offset` over to the front of the next chunk: the packet there
/// may only be cut short, and what a scan finds after its key may be bytes of
/// its value.
///
/// A key whose outer length is wrong and runs past the chunk is carried the same
/// way, and no later chunk completes it. When the carried bytes outgrow the
/// largest packet the caller expects, it drops the first four of them and walks
/// again. The carried bytes are scanned again with each chunk, so a chunk is
/// best no smaller than a packet.
///
/// ```
/// use marlin_klv::{encode, packets, KlvSplitError, St0601};
///
/// let mut stream = Vec::new();
/// for timestamp_us in [1, 2, 3] {
///     encode(&St0601::new(timestamp_us), &mut stream)?;
/// }
///
/// let mut carried = Vec::new();
/// let mut found = 0;
/// for chunk in stream.chunks(20) {
///     carried.extend_from_slice(chunk);
///     let mut carry_from = carried.len();
///     for item in packets(&carried) {
///         match item {
///             Ok(_packet) => found += 1,
///             Err(KlvSplitError::Truncated { offset, .. }) => {
///                 carry_from = offset;
///                 break;
///             }
///             Err(_not_a_packet) => {}
///         }
///     }
///     carried.drain(..carry_from);
/// }
/// assert_eq!(found, 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn packets(input: &[u8]) -> Packets<'_> {
    Packets { input, offset: 0 }
}

/// Frame the packet that starts at `start`, which is inside `input`.
fn frame_at(input: &[u8], start: usize) -> Result<Packet<'_>, Unframed> {
    let rest = input.get(start..).unwrap_or(&[]);
    if !rest.starts_with(&KEY_PREFIX) {
        return Err(if may_begin_key(rest) {
            Unframed::Truncated
        } else {
            Unframed::NotAKey
        });
    }
    let Some(key) = rest.first_chunk::<16>() else {
        return Err(Unframed::Truncated);
    };
    let (value_len, value_start) =
        ber_decode_len(input, start + key.len()).map_err(|err| match err {
            KlvDecodeError::LengthOverflow => Unframed::LengthOverflow,
            // The reader's one other error is a read past the end of the buffer.
            _ => Unframed::Truncated,
        })?;
    let end = value_start
        .checked_add(value_len)
        .ok_or(Unframed::LengthOverflow)?;
    match (input.get(start..end), input.get(value_start..end)) {
        (Some(bytes), Some(value)) => Ok(Packet {
            key,
            bytes,
            value,
            offset: start,
        }),
        _ => Err(Unframed::Truncated),
    }
}

/// The first offset at or after `from` where a whole packet begins, or the length
/// of `input` when there is none.
fn next_packet(input: &[u8], from: usize) -> usize {
    let mut at = next_candidate(input, from);
    while at < input.len() && frame_at(input, at).is_err() {
        at = next_candidate(input, at + 1);
    }
    at
}

/// The first offset at or after `from` where a key may begin, or the length of
/// `input` when there is none.
fn next_candidate(input: &[u8], from: usize) -> usize {
    let [first, ..] = KEY_PREFIX;
    let mut at = from;
    while let Some(rest) = input.get(at..) {
        let Some(skip) = rest.iter().position(|byte| *byte == first) else {
            break;
        };
        at += skip;
        if may_begin_key(rest.get(skip..).unwrap_or(&[])) {
            return at;
        }
        at += 1;
    }
    input.len()
}

/// Whether `rest` begins with the key prefix, or is the start of it: a buffer
/// that ends partway through the prefix may hold the start of a key.
fn may_begin_key(rest: &[u8]) -> bool {
    !rest.is_empty()
        && rest
            .iter()
            .zip(KEY_PREFIX)
            .all(|(byte, want)| *byte == want)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use alloc::{vec, vec::Vec};

    use crate::testing::{raw_packet, KlvBuilder};
    use crate::{decode, KlvDecodeError, UAS_LS_KEY};

    /// MISB ST 0903 VMTI Local Set: a key this crate does not decode.
    const VMTI_LS_KEY: [u8; 16] = [
        0x06, 0x0E, 0x2B, 0x34, 0x02, 0x0B, 0x01, 0x01, 0x0E, 0x01, 0x03, 0x03, 0x06, 0x00, 0x00,
        0x00,
    ];

    fn split(input: &[u8]) -> Vec<Result<Packet<'_>, KlvSplitError>> {
        packets(input).collect()
    }

    /// The `(offset, length)` of every item, a packet or an error.
    fn spans(input: &[u8]) -> Vec<(usize, usize)> {
        packets(input)
            .map(|item| match item {
                Ok(packet) => (packet.offset(), packet.as_bytes().len()),
                Err(err) => (err.offset(), err.count()),
            })
            .collect()
    }

    #[test]
    fn an_empty_buffer_yields_nothing() {
        assert_eq!(split(&[]), vec![]);
    }

    #[test]
    fn one_packet_is_yielded_whole() {
        let buffer = KlvBuilder::new().timestamp(7).build();

        let items = split(&buffer);

        assert_eq!(items.len(), 1);
        let packet = items[0].clone().unwrap();
        assert_eq!(packet.key(), &UAS_LS_KEY);
        assert_eq!(packet.as_bytes(), buffer.as_slice());
        // 16 bytes of key and one octet of outer length come before the value.
        assert_eq!(packet.value(), &buffer[17..]);
        assert_eq!(packet.offset(), 0);
    }

    #[test]
    fn two_packets_back_to_back_are_yielded_in_order() {
        let first = KlvBuilder::new().timestamp(1).build();
        let second = KlvBuilder::new().timestamp(2).version(19).build();
        let buffer = [first.clone(), second.clone()].concat();

        let items = split(&buffer);

        assert_eq!(items.len(), 2);
        let (a, b) = (items[0].clone().unwrap(), items[1].clone().unwrap());
        assert_eq!((a.offset(), a.as_bytes()), (0, first.as_slice()));
        assert_eq!((b.offset(), b.as_bytes()), (first.len(), second.as_slice()));
    }

    #[test]
    fn each_yielded_uas_packet_decodes() {
        let buffer = [
            KlvBuilder::new().timestamp(1).build(),
            KlvBuilder::new().timestamp(2).build(),
        ]
        .concat();

        let timestamps: Vec<u64> = packets(&buffer)
            .map(|item| decode(item.unwrap().as_bytes()).unwrap().timestamp_us)
            .collect();

        assert_eq!(timestamps, vec![1, 2]);
    }

    #[test]
    fn a_packet_that_fails_decode_does_not_lose_the_one_after_it() {
        let buffer = [
            KlvBuilder::new().timestamp(1).build_bad_checksum(),
            KlvBuilder::new().timestamp(2).build(),
        ]
        .concat();

        let decoded: Vec<_> = packets(&buffer)
            .map(|item| decode(item.unwrap().as_bytes()).map(|set| set.timestamp_us))
            .collect();

        assert!(matches!(
            decoded[0],
            Err(KlvDecodeError::BadChecksum { .. })
        ));
        assert_eq!(decoded[1], Ok(2));
    }

    #[test]
    fn a_packet_of_another_key_is_yielded() {
        let vmti = raw_packet(&VMTI_LS_KEY, &[0x01, 0x02, 0xAB, 0xCD]);
        let uas = KlvBuilder::new().timestamp(1).build();
        let buffer = [vmti.clone(), uas.clone()].concat();

        let items = split(&buffer);

        assert_eq!(items.len(), 2);
        let other = items[0].clone().unwrap();
        assert_eq!(other.key(), &VMTI_LS_KEY);
        assert_eq!(other.value(), &[0x01, 0x02, 0xAB, 0xCD]);
        assert_eq!(other.as_bytes(), vmti.as_slice());
        assert_eq!(items[1].clone().unwrap().key(), &UAS_LS_KEY);
    }

    #[test]
    fn only_the_four_byte_prefix_of_a_key_is_checked() {
        let mut key = [0xFF; 16];
        key[..4].copy_from_slice(&KEY_PREFIX);
        let buffer = raw_packet(&key, &[0xAA]);

        let packet = split(&buffer)[0].clone().unwrap();

        assert_eq!(packet.key(), &key);
        assert_eq!(packet.value(), &[0xAA]);
    }

    #[test]
    fn an_outer_length_of_zero_yields_an_empty_value() {
        let buffer = [
            raw_packet(&VMTI_LS_KEY, &[]),
            raw_packet(&VMTI_LS_KEY, &[0x01]),
        ]
        .concat();

        let items = split(&buffer);

        assert_eq!(items[0].clone().unwrap().value(), &[] as &[u8]);
        assert_eq!(items[0].clone().unwrap().as_bytes().len(), 17);
        assert_eq!(items[1].clone().unwrap().offset(), 17);
    }

    #[test]
    fn a_long_form_outer_length_is_read() {
        let value = vec![0x5A; 300];
        let buffer = raw_packet(&VMTI_LS_KEY, &value);
        // 300 takes the long form: 0x82 and two octets.
        assert_eq!(buffer[16..19], [0x82, 0x01, 0x2C]);

        let packet = split(&buffer)[0].clone().unwrap();

        assert_eq!(packet.value(), value.as_slice());
        assert_eq!(packet.as_bytes().len(), buffer.len());
    }

    #[test]
    fn a_long_form_outer_length_that_is_not_minimal_is_read() {
        // 0x81 0x02 declares 2, which the short form holds in one octet.
        let mut buffer = VMTI_LS_KEY.to_vec();
        buffer.extend_from_slice(&[0x81, 0x02, 0xAA, 0xBB]);

        let packet = split(&buffer)[0].clone().unwrap();

        assert_eq!(packet.value(), &[0xAA, 0xBB]);
    }

    #[test]
    fn a_buffer_with_no_key_is_one_not_a_key() {
        let buffer = [0x00, 0x47, 0xFF, 0x06, 0x0E, 0x00];

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::NotAKey {
                offset: 0,
                count: 6
            })]
        );
    }

    #[test]
    fn bytes_before_a_packet_are_not_a_key_and_the_packet_is_yielded() {
        let packet = KlvBuilder::new().timestamp(1).build();
        let buffer = [vec![0xFF, 0xFF, 0xFF], packet.clone()].concat();

        let items = split(&buffer);

        assert_eq!(
            items[0],
            Err(KlvSplitError::NotAKey {
                offset: 0,
                count: 3
            })
        );
        let found = items[1].clone().unwrap();
        assert_eq!((found.offset(), found.as_bytes()), (3, packet.as_slice()));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn bytes_between_two_packets_are_one_not_a_key() {
        let first = KlvBuilder::new().timestamp(1).build();
        let second = KlvBuilder::new().timestamp(2).build();
        let buffer = [first.clone(), vec![0x00; 5], second.clone()].concat();

        let items = split(&buffer);

        assert_eq!(items.len(), 3);
        assert_eq!(
            items[1],
            Err(KlvSplitError::NotAKey {
                offset: first.len(),
                count: 5
            })
        );
        assert_eq!(items[2].clone().unwrap().as_bytes(), second.as_slice());
    }

    #[test]
    fn bytes_after_the_last_packet_are_not_a_key_to_the_end() {
        let packet = KlvBuilder::new().timestamp(1).build();
        let buffer = [packet.clone(), vec![0xFF; 4]].concat();

        let items = split(&buffer);

        assert_eq!(
            items[1],
            Err(KlvSplitError::NotAKey {
                offset: packet.len(),
                count: 4
            })
        );
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_packet_cut_short_is_truncated_to_the_end_of_the_buffer() {
        let packet = KlvBuilder::new().timestamp(1).build();
        let cut = &packet[..packet.len() - 1];

        assert_eq!(
            split(cut),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: cut.len()
            })]
        );
    }

    #[test]
    fn a_cut_packet_after_a_whole_one_is_truncated_from_its_own_offset() {
        let whole = KlvBuilder::new().timestamp(1).build();
        let cut = KlvBuilder::new().timestamp(2).build();
        let buffer = [whole.as_slice(), &cut[..20]].concat();

        let items = split(&buffer);

        assert_eq!(items[0].clone().unwrap().as_bytes(), whole.as_slice());
        // A reader of chunks carries the bytes from this offset over.
        assert_eq!(
            items[1],
            Err(KlvSplitError::Truncated {
                offset: whole.len(),
                count: 20
            })
        );
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_key_cut_short_is_truncated() {
        let buffer = &UAS_LS_KEY[..10];

        assert_eq!(
            split(buffer),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: 10
            })]
        );
    }

    #[test]
    fn a_key_with_no_outer_length_is_truncated() {
        assert_eq!(
            split(&UAS_LS_KEY),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: 16
            })]
        );
    }

    #[test]
    fn an_outer_length_cut_inside_its_octets_is_truncated() {
        // 0x82 promises two octets of length and the buffer holds one.
        let mut buffer = UAS_LS_KEY.to_vec();
        buffer.extend_from_slice(&[0x82, 0x01]);

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: 18
            })]
        );
    }

    #[test]
    fn a_buffer_that_ends_partway_through_the_prefix_is_truncated_there() {
        let packet = KlvBuilder::new().timestamp(1).build();
        let buffer = [packet.as_slice(), &[0x06, 0x0E]].concat();

        let items = split(&buffer);

        assert_eq!(
            items[1],
            Err(KlvSplitError::Truncated {
                offset: packet.len(),
                count: 2
            })
        );
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn bytes_before_a_cut_prefix_are_not_a_key_and_the_cut_prefix_is_truncated() {
        let buffer = [0xFF, 0xFF, 0x06, 0x0E, 0x2B];

        assert_eq!(
            split(&buffer),
            vec![
                Err(KlvSplitError::NotAKey {
                    offset: 0,
                    count: 2
                }),
                Err(KlvSplitError::Truncated {
                    offset: 2,
                    count: 3
                }),
            ]
        );
    }

    #[test]
    fn a_short_tail_that_is_not_the_start_of_the_prefix_is_not_a_key() {
        // 0x06 begins the prefix, 0xFF does not continue it.
        let buffer = [0x06, 0xFF];

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::NotAKey {
                offset: 0,
                count: 2
            })]
        );
    }

    #[test]
    fn a_wrong_outer_length_past_the_buffer_does_not_lose_the_packet_after_it() {
        // The first packet declares 127 bytes of value and holds 4.
        let mut damaged = UAS_LS_KEY.to_vec();
        damaged.extend_from_slice(&[0x7F, 0x01, 0x02, 0x03, 0x04]);
        let whole = KlvBuilder::new().timestamp(2).build();
        let buffer = [damaged.clone(), whole.clone()].concat();

        let items = split(&buffer);

        assert_eq!(
            items[0],
            Err(KlvSplitError::Truncated {
                offset: 0,
                count: damaged.len()
            })
        );
        let found = items[1].clone().unwrap();
        assert_eq!(found.offset(), damaged.len());
        assert_eq!(found.as_bytes(), whole.as_slice());
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn the_scan_after_an_outer_length_no_usize_holds_starts_after_the_four_byte_prefix() {
        // The prefix again at bytes 4 to 7 of a key whose length is unusable: the
        // scan finds it there, inside the 16 bytes of the first key.
        let mut buffer = KEY_PREFIX.to_vec();
        buffer.extend_from_slice(&KEY_PREFIX);
        buffer.extend_from_slice(&[0x00; 8]);
        buffer.push(0x80);

        assert_eq!(
            split(&buffer),
            vec![
                Err(KlvSplitError::LengthOverflow {
                    offset: 0,
                    count: 4
                }),
                Err(KlvSplitError::Truncated {
                    offset: 4,
                    count: 13
                }),
            ]
        );
    }

    #[test]
    fn an_indefinite_outer_length_is_length_overflow_and_the_walk_goes_on() {
        let mut damaged = UAS_LS_KEY.to_vec();
        damaged.extend_from_slice(&[0x80, 0x01, 0x02]);
        let whole = KlvBuilder::new().timestamp(2).build();
        let buffer = [damaged.clone(), whole.clone()].concat();

        let items = split(&buffer);

        assert_eq!(
            items[0],
            Err(KlvSplitError::LengthOverflow {
                offset: 0,
                count: damaged.len()
            })
        );
        assert_eq!(items[1].clone().unwrap().as_bytes(), whole.as_slice());
    }

    #[test]
    fn an_outer_length_of_more_octets_than_a_usize_is_length_overflow() {
        let mut buffer = UAS_LS_KEY.to_vec();
        buffer.push(0x89);
        buffer.extend_from_slice(&[0x00; 9]);

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::LengthOverflow {
                offset: 0,
                count: buffer.len()
            })]
        );
    }

    #[test]
    fn an_outer_length_that_ends_past_usize_max_is_length_overflow() {
        let mut buffer = UAS_LS_KEY.to_vec();
        buffer.push(0x80 | u8::try_from(size_of::<usize>()).unwrap());
        buffer.extend_from_slice(&[0xFF; size_of::<usize>()]);

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::LengthOverflow {
                offset: 0,
                count: buffer.len()
            })]
        );
    }

    #[test]
    fn each_key_whose_outer_length_no_usize_holds_yields_its_own_error() {
        let mut damaged = UAS_LS_KEY.to_vec();
        damaged.push(0x80);
        let buffer = [damaged.clone(), damaged.clone()].concat();

        assert_eq!(
            split(&buffer),
            vec![
                Err(KlvSplitError::LengthOverflow {
                    offset: 0,
                    count: 17
                }),
                Err(KlvSplitError::LengthOverflow {
                    offset: 17,
                    count: 17
                }),
            ]
        );
    }

    #[test]
    fn an_outer_length_too_large_that_fits_the_buffer_takes_the_next_packet_in() {
        // What a step that reads no item cannot see: the first packet's outer
        // length is raised to cover the second packet too.
        let first = KlvBuilder::new().timestamp(1).build();
        let second = KlvBuilder::new().timestamp(2).build();
        let mut buffer = [first.clone(), second.clone()].concat();
        buffer[16] += u8::try_from(second.len()).unwrap();

        let items = split(&buffer);

        assert_eq!(items.len(), 1);
        let merged = items[0].clone().unwrap();
        assert_eq!(merged.as_bytes().len(), buffer.len());
        assert!(decode(merged.as_bytes()).is_err());
    }

    #[test]
    fn the_scan_after_a_key_whose_outer_length_runs_past_the_buffer_starts_after_the_prefix() {
        // A whole packet starts at byte 4, inside the 16 bytes of a key whose outer
        // length runs past the buffer. Byte 12 of the inner key is where the octet
        // of that outer length is read: 0x7F, 127 bytes the buffer does not hold.
        let mut inner_key = [0x00; 16];
        inner_key[..4].copy_from_slice(&KEY_PREFIX);
        inner_key[12] = 0x7F;
        let inner = raw_packet(&inner_key, &[0xAA]);
        let buffer = [&KEY_PREFIX[..], &inner].concat();

        let items = split(&buffer);

        assert_eq!(
            items[0],
            Err(KlvSplitError::Truncated {
                offset: 0,
                count: 4
            })
        );
        let found = items[1].clone().unwrap();
        assert_eq!((found.offset(), found.as_bytes()), (4, inner.as_slice()));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn the_scan_after_bytes_that_are_not_a_key_starts_at_the_next_byte() {
        // 0x06 begins the prefix, and the key begins one byte after it.
        let packet = KlvBuilder::new().timestamp(1).build();
        let buffer = [&[0x06][..], &packet].concat();

        let items = split(&buffer);

        assert_eq!(
            items[0],
            Err(KlvSplitError::NotAKey {
                offset: 0,
                count: 1
            })
        );
        let found = items[1].clone().unwrap();
        assert_eq!((found.offset(), found.as_bytes()), (1, packet.as_slice()));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_cut_packet_whose_last_byte_begins_the_prefix_is_one_truncated() {
        // The second byte of this timestamp is 0x06, and the cut comes after it.
        let packet = KlvBuilder::new().timestamp(0x0006_0A24_181E_4000).build();
        let cut = &packet[..21];
        assert_eq!(cut[20], 0x06);

        assert_eq!(
            split(cut),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: 21
            })]
        );
    }

    #[test]
    fn a_cut_packet_that_holds_the_prefix_in_its_value_is_one_truncated() {
        let mut value = vec![0x00; 8];
        value.extend_from_slice(&KEY_PREFIX);
        value.extend_from_slice(&[0x00; 8]);
        let packet = raw_packet(&VMTI_LS_KEY, &value);
        let cut = &packet[..packet.len() - 1];

        assert_eq!(
            split(cut),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: cut.len()
            })]
        );
    }

    #[test]
    fn a_key_that_frames_no_whole_packet_inside_a_truncated_span_is_part_of_the_span() {
        // The outer length of the first key runs past the buffer, and that of the
        // second is the indefinite form. No whole packet follows, so more input may
        // still complete the first.
        let mut buffer = UAS_LS_KEY.to_vec();
        buffer.extend_from_slice(&[0x7F, 0x01]);
        buffer.extend_from_slice(&UAS_LS_KEY);
        buffer.push(0x80);

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: buffer.len()
            })]
        );
    }

    #[test]
    fn a_key_whose_packet_is_cut_short_inside_a_truncated_span_is_part_of_the_span() {
        // Two keys, each with an outer length that runs past the buffer. The second
        // has its 16 bytes and its length octet, and frames no whole packet either.
        let mut cut = UAS_LS_KEY.to_vec();
        cut.extend_from_slice(&[0x7F, 0x01]);
        let buffer = [cut.clone(), cut].concat();

        assert_eq!(
            split(&buffer),
            vec![Err(KlvSplitError::Truncated {
                offset: 0,
                count: buffer.len()
            })]
        );
    }

    #[test]
    fn a_cut_packet_whose_value_holds_a_whole_packet_is_yielded_as_that_packet() {
        // What a step that reads no item cannot see: a universal set holds the
        // 16-byte keys of its own items, and each item frames as a packet.
        let mut universal_key = [0x00; 16];
        universal_key[..6].copy_from_slice(&[0x06, 0x0E, 0x2B, 0x34, 0x02, 0x01]);
        let first_item = raw_packet(&VMTI_LS_KEY, &[0x01]);
        let second_item = raw_packet(&VMTI_LS_KEY, &[0x02, 0x03]);
        let universal_set = raw_packet(&universal_key, &[first_item.clone(), second_item].concat());
        let cut = &universal_set[..universal_set.len() - 1];

        let items = split(cut);

        assert_eq!(
            items[0],
            Err(KlvSplitError::Truncated {
                offset: 0,
                count: 17
            })
        );
        let found = items[1].clone().unwrap();
        assert_eq!(
            (found.offset(), found.as_bytes()),
            (17, first_item.as_slice())
        );
        assert_eq!(
            items[2],
            Err(KlvSplitError::Truncated {
                offset: 17 + first_item.len(),
                count: 18
            })
        );
        assert_eq!(items.len(), 3);
    }

    /// Walk `carried` by the rule for a caller that reads in chunks: the packets
    /// go to `read`, and the bytes from the first `Truncated` on stay in `carried`.
    fn read_and_carry(carried: &mut Vec<u8>, read: &mut Vec<Vec<u8>>) {
        let mut carry_from = carried.len();
        for item in packets(carried) {
            match item {
                Ok(packet) => read.push(packet.as_bytes().to_vec()),
                Err(KlvSplitError::Truncated { offset, .. }) => {
                    carry_from = offset;
                    break;
                }
                Err(_) => {}
            }
        }
        carried.drain(..carry_from);
    }

    #[test]
    fn stopping_at_the_first_truncated_and_carrying_it_over_loses_no_packet() {
        // The rule the doc of `packets` gives a caller that reads in chunks, at
        // every chunk length, over sound packets that are easy to cut wrongly.
        //
        // ST 0601 Tag 48 nests the ST 0102 security set, whose Tag 21 is a 16-byte
        // key. The item after it reads as an outer length that the bytes satisfy.
        let mut security = vec![22, 2, 0, 12, 21, 16];
        security.extend_from_slice(&VMTI_LS_KEY);
        security.extend_from_slice(&[3, 2, b'/', b'/']);
        // A universal set: each of its items has a 16-byte key of its own.
        let mut universal_key = [0x00; 16];
        universal_key[..6].copy_from_slice(&[0x06, 0x0E, 0x2B, 0x34, 0x02, 0x01]);
        let items = [
            raw_packet(&VMTI_LS_KEY, &[0x01]),
            raw_packet(&VMTI_LS_KEY, &[0x02, 0x03]),
        ]
        .concat();
        let sent = vec![
            KlvBuilder::new().timestamp(1).build(),
            // The second byte of this timestamp begins the key prefix.
            KlvBuilder::new()
                .timestamp(0x0006_0A24_181E_4000)
                .version(19)
                .build(),
            raw_packet(&VMTI_LS_KEY, &[0x5A; 150]),
            // The whole key prefix inside a value.
            KlvBuilder::new().timestamp(3).tag(200, &KEY_PREFIX).build(),
            KlvBuilder::new().timestamp(4).tag(48, &security).build(),
            raw_packet(&universal_key, &items),
            KlvBuilder::new().timestamp(5).build(),
        ];
        let stream = sent.concat();

        for chunk_len in 1..=stream.len() {
            let mut carried: Vec<u8> = Vec::new();
            let mut read: Vec<Vec<u8>> = Vec::new();
            for chunk in stream.chunks(chunk_len) {
                carried.extend_from_slice(chunk);
                read_and_carry(&mut carried, &mut read);
            }

            assert_eq!(read, sent, "chunks of {chunk_len}");
            assert!(carried.is_empty(), "chunks of {chunk_len}");
        }
    }

    #[test]
    fn a_wrong_outer_length_is_passed_once_the_carried_bytes_outgrow_the_largest_packet() {
        // The second half of the rule for chunks: this key declares 65535 bytes
        // that never come, so no chunk completes it.
        const LARGEST_PACKET: usize = 128;
        let mut damaged = UAS_LS_KEY.to_vec();
        damaged.extend_from_slice(&[0x82, 0xFF, 0xFF, 0x01, 0x02, 0x03, 0x04]);
        let sent = vec![
            KlvBuilder::new().timestamp(1).build(),
            KlvBuilder::new().timestamp(2).build(),
            KlvBuilder::new().timestamp(3).version(19).build(),
            KlvBuilder::new().timestamp(4).build(),
            KlvBuilder::new().timestamp(5).version(19).build(),
            KlvBuilder::new().timestamp(6).build(),
        ];
        let stream = [sent[0].clone(), damaged, sent[1..].concat()].concat();

        for chunk_len in [1, 7, 16, 64, stream.len()] {
            let mut carried: Vec<u8> = Vec::new();
            let mut read: Vec<Vec<u8>> = Vec::new();
            for chunk in stream.chunks(chunk_len) {
                carried.extend_from_slice(chunk);
                read_and_carry(&mut carried, &mut read);
                while carried.len() > LARGEST_PACKET {
                    carried.drain(..KEY_PREFIX.len());
                    read_and_carry(&mut carried, &mut read);
                }
            }

            assert_eq!(read, sent, "chunks of {chunk_len}");
            assert!(carried.is_empty(), "chunks of {chunk_len}");
        }
    }

    #[test]
    fn the_items_tile_the_buffer() {
        let whole = KlvBuilder::new().timestamp(1).build();
        let mut bad_length = UAS_LS_KEY.to_vec();
        bad_length.extend_from_slice(&[0x80, 0x00]);
        let buffer = [
            &[0xFF, 0x06][..],
            &whole,
            &[0x00; 3],
            &bad_length,
            &raw_packet(&VMTI_LS_KEY, &[0x09; 200]),
            &whole[..18],
            &[0x06, 0x0E, 0x2B],
        ]
        .concat();

        let spans = spans(&buffer);

        let mut next = 0;
        for (offset, len) in &spans {
            assert_eq!(*offset, next, "an item starts where the one before ended");
            assert!(*len > 0);
            next = offset + len;
        }
        assert_eq!(
            next,
            buffer.len(),
            "the last item ends where the buffer does"
        );
        // Not a key, packet, not a key, bad length, packet, and one span for the cut
        // packet with the cut prefix after it.
        assert_eq!(spans.len(), 6);
    }

    #[test]
    fn the_iterator_stays_ended() {
        let buffer = KlvBuilder::new().timestamp(1).build();
        let mut items = packets(&buffer);

        assert!(items.next().is_some());
        assert_eq!(items.next(), None);
        assert_eq!(items.next(), None);
    }

    #[test]
    fn a_split_error_answers_for_its_span() {
        let errors = [
            KlvSplitError::NotAKey {
                offset: 3,
                count: 5,
            },
            KlvSplitError::Truncated {
                offset: 3,
                count: 5,
            },
            KlvSplitError::LengthOverflow {
                offset: 3,
                count: 5,
            },
        ];

        for err in errors {
            assert_eq!((err.offset(), err.count()), (3, 5), "{err}");
        }
    }
}
