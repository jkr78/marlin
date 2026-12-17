# A KLV decode takes exactly one packet

A MISB ST 0601 packet is a 16-byte key, an outer length, and the items
that length covers. SMPTE ST 336:2017, 7.4, states what the outer length
means: "The Value of a Local Set shall be a sequence of KLV-encoded items
whose total length is given by the Length field." ITU-R BT.1563-1, 3.3,
carries the same sentence, and MISB ST 0107 binds every local set to
ST 336 (requirement ST 0107.3-03).

The requirement binds the sender. ST 0601, ST 0107, ST 0902 and ST 1402
give a receiver no rule for a packet that breaks it. Through 0.3.0
`decode` checked only that the end the outer length declares was not
past the input. It read each item against the end of the input, so an
item that began inside the packet and ended after it was decoded, and it
ignored every byte after the declared end. A packet with an outer length
of 11, a Tag 2 and then a Tag 1 whose value ended 3 bytes later decoded
when the checksum matched. An input that held two packets decoded to the
first, with no sign of the second.

From 0.4.0 the input to `decode` and to `precision_timestamp_us` is
exactly one packet:

- Bytes after the declared end fail with
  `KlvDecodeError::TrailingBytes { offset, count }`. `offset` is the
  declared end, which is the length of the packet.
- An item whose length octets or value run past the declared end fails
  with `KlvDecodeError::ItemOverrun { tag, offset }`. `offset` is the
  first byte of the item. An item whose own length is the indefinite
  form or is too large for the platform stays `LengthOverflow`.
- `Truncated` means only that the input is shorter than the key or the
  outer length demands. It is the one framing fault more input can cure.
- Both faults are framing, and framing is reported in the order it is
  read: `BadKey`; `Truncated` or `LengthOverflow` for the outer length;
  `TrailingBytes`; then `ItemOverrun` or `LengthOverflow` for an item.
  The faults ADR-0016 orders come after.

ADR-0008 lists the structural reasons a decode fails, and ADR-0016 added
two for a KLV set. This ADR adds two more.

The reason is the suite's rule for an ambiguous wire format: the decoder
does not guess. Bytes after the declared end are a second packet,
padding the transport added, or the sign that the outer length is wrong,
and `decode` cannot tell which. Ignoring them answers "the first packet
is all there is" for every case, and loses the second packet without a
trace in the one case where the input was well formed.

An item past the declared end gets a variant of its own because its
cause and its cure differ from a short input. `Truncated` on a complete
input points at the transport, when the sender's lengths disagree
with each other. A caller that waits for more bytes on `Truncated` would
wait forever on such a packet.

Consequences: one unit of the transport may hold several packets. SMPTE
RP 217, 4.2, lets a PES packet carry several KLV items, "appended
without filler", and MISB ST 1402 follows it for asynchronous metadata
(requirement ST 1402-18). `jmisb` and `klvdata` walk such a buffer packet
by packet; `marlin-klv` has no function that does, so a caller cuts the
buffer itself. `TrailingBytes.offset` is where the first packet ends.
That was the state when this was decided; `packets` now does it
(ADR-0018).
`encode` appends to its output, so two calls on one buffer leave two
packets that `decode` refuses as one input and takes one at a time.

A fault in the outer length is reported as framing and never reaches the
checksum. An outer length that is too small is `TrailingBytes`, and
then no item is read: `ItemOverrun` is reached only when the input ends
at the declared end. The checksum cannot rank first, because the final
item is found through the outer length.

`precision_timestamp_us` reports `TrailingBytes`, and `ItemOverrun` for
an item it walks. It still stops at the first Tag 2, so an item after
that one is not read.

## Considered options

- Ignore the bytes after the declared end, as `decode` did through
  0.3.0, and bound the items by the declared end. It accepts every
  input 0.3.0 accepted apart from the item that runs past the end. A
  caller with two packets still gets one and is told nothing.
- Decode the first packet and return the rest of the input. It walks a
  buffer of several packets in one loop, but the walk stops at the first
  packet that fails: a mismatching checksum in one packet loses every
  packet after it. Cutting a buffer needs only the key and the outer
  length, so it belongs in a step before `decode` that reads no item.
- `Truncated` for the item that runs past the declared end. It needs no
  new variant. It reports a complete input as cut short, and it leaves
  `Truncated` with two meanings of which more input cures one.
