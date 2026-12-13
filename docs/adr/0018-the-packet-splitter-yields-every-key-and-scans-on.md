# The packet splitter yields every key and scans past what it cannot frame

`decode` takes exactly one packet (ADR-0017), and one unit of the
transport may hold several: a PES payload under SMPTE RP 217, a file of
recorded metadata. From 0.4.0 `packets` splits such a buffer. It reads
the key and the outer length of each packet and no item, which is all a
split needs, so a packet that fails `decode` does not lose the ones
after it.

What it does with the rest of the buffer is decided here:

- It yields every packet, whatever its key. A stream under RP 217 may
  carry other sets beside ST 0601 (ST 0903, ST 0806, EG 0104), each a
  well-formed key, outer length and value. The caller keeps the packets
  whose key is `UAS_LS_KEY`.
- A key is recognised by its first four bytes, `06 0E 2B 34`. The other
  twelve say which set the packet carries, which is the caller's
  question.
- Bytes it cannot frame are yielded as one `KlvSplitError` that covers
  them, and the walk goes on after them. Bytes that do not begin with
  the four are `NotAKey`, and the scan starts at the byte after the
  first of them. A key whose outer length runs past the buffer is
  `Truncated`, one whose outer length no `usize` holds is
  `LengthOverflow`, and for both the scan starts after the four bytes
  of that key.
- A `NotAKey` and a `LengthOverflow` end where a key may begin. A
  `Truncated` ends at the next whole packet, or where the buffer ends
  when there is none: a key inside it that frames no whole packet is
  part of it.
- A buffer that ends partway through the four bytes is `Truncated`: it
  may hold the start of a key, and more input can complete it.
- The items tile the buffer. Each starts where the one before it ended
  and the last ends where the buffer does, so every byte belongs to one
  packet or one error.

The suite's rule for an ambiguous wire format is that the decoder does
not guess, and a scan for the next key looks like a guess. It is not
one, because nothing is decoded on it and nothing is dropped unseen.
The error is always yielded before the walk goes on, so a caller that
wants the strict reading stops at the first `Err`. Every packet found
after an error is still a key and an outer length that fit the buffer,
and `decode` and its checksum judge it like any other.

`Truncated` does not end the walk, because the splitter cannot tell a
packet cut short from a wrong outer length. The Motion Imagery Handbook
(MISP-2020.1) describes the same scan after a wrong length, from after
the first four bytes of the key. For a buffer that gets no more input,
a whole packet further on is the best evidence there is: the walk
takes the outer length for wrong and ends the span there. With no
whole packet further on, the span runs to the end of the buffer and
the cut packet is reported once.

A caller that reads a stream in chunks does get more input, and for it
that evidence is not good enough. A value can hold a whole packet of
its own: a universal set holds the 16-byte keys of its items, and an
ST 0601 set may nest the ST 0102 security set, whose Item Designator
ID is a 16-byte key. A scan that starts inside such a packet yields
what it finds there. So the rule for chunks does not use the scan: stop
the walk at the first `Truncated` and carry the bytes from its offset
over to the next chunk. That never reads inside a packet that may only
be cut short. Its cost is a wrong outer length that runs past the
chunk, which holds the stream until the caller gives up on it: when the
carried bytes outgrow the largest packet it expects, it drops the
first four and walks again.

Consequences: the splitter reads no item, and two things follow that it
cannot see. An outer length that is too large and still ends inside the
buffer takes the packets after it into one packet; `decode` refuses
that packet and the ones inside it are lost. And a scan that starts
inside a packet whose value holds whole packets yields those, which
happens when that packet's outer length is wrong or the buffer ends
before the packet does. A caller that wants to recover the packets
inside one `decode` refused runs `packets` again over the bytes after
that packet's first four.

The Python binding softens one part of this. `marlin.klv.packets`
follows the binding's rule for an iterator: lenient iteration is the
default and skips what Rust yields as an `Err`, and `strict=True`
raises it. So under the default the bytes that cannot be framed are
skipped unseen, a packet cut short at the end of the buffer included,
as a cut sentence is by the parsers. One rule for every `marlin`
iterator was ranked above the splitter's own, and a Python caller who
wants every span iterates strictly, where `next()` resumes after each
error.

`KlvSplitError` is a type of its own. `KlvDecodeError::Truncated` points
at the missing bytes and not at the packet, `BadKey` means a key that
is not the UAS Datalink one, which is no fault here, and
`LengthOverflow` carries no span. One enum for both functions would
also give each of them variants it never returns.

## Considered options

- Yield only UAS Datalink packets and pass over the rest. It hides
  packets the caller may want, and it puts knowledge of one set into a
  step that reads none. `klvdata` hands an unknown key back as an
  element of its own, and `jmisb` documents the same.
- Yield a packet of another key as an error. A well-formed ST 0903
  packet is not a fault.
- End the walk at the first bytes that cannot be framed, as `jmisb`
  does by throwing. One wrong outer length then loses the rest of a
  recorded file, and a caller that wants to go on writes the scan by
  hand.
- Scan without reporting, as the streaming NMEA parser drops the
  bytes before a sentence start. Noise between sentences is ordinary on
  a serial line. RP 217 appends packets "without filler", so bytes
  between two packets are a defect the caller should see.
- End the walk at `Truncated`. It gives a reader of chunks its tail
  directly, and it is the option above again for the one case where the
  wrong outer length is large. A reader of chunks gets the same by
  stopping there itself.
- End a `Truncated` where a key may begin, as the other two errors end.
  Built first and dropped at review. The second byte of a Tag 2
  timestamp is `06` for every time from July 2023 to June 2032, so a
  packet cut just after it yielded a `Truncated` for the packet and a
  second one for that byte: two errors for one cut packet.
- Tell a reader of chunks to carry the last item over when it is a
  `Truncated`. Documented first and dropped at review. It reads on
  inside the cut packet, and on a sound stream of five packets, one
  with an ST 0102 Item Designator ID and one a universal set, it lost
  or split a packet at 75 of 206 chunk lengths. Stopping at the first
  `Truncated` lost none.
- Check more of the key than four bytes. The other twelve have
  structure, but checking it refuses packets the splitter can
  frame, for a question the caller answers anyway.
- Yield the errors as values in Python, a `Packet` or a
  `KlvSplitError` from one iterator. It keeps every span in view under
  the default. No other `marlin` iterator yields an error, and every
  loop would need an `isinstance` check.
- A splitter that buffers, fed chunk by chunk. Every unit named above
  arrives whole, and a reader of chunks has a rule that is correct for
  a sound stream. A splitter that buffers would hold the cap on a wrong
  outer length that such a reader now applies by hand. Not built until
  a consumer has a byte stream of KLV it cannot hold whole.
