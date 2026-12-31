# marlin

Sans-I/O decoders for marine wire formats: NMEA 0183 sentences, AIS
(AIVDM/AIVDO) messages and MISB ST 0601 KLV. One context; the terms
below are the ones the code, docs and tests use.

## Language

### Framing

**Armor**:
The 6-bit ASCII packing of an AIS payload inside a sentence.
_Avoid_: sixbit, 6-bit encoding

**Sentence**:
One NMEA 0183 sentence, from `$` or `!` to the checksum, or to its last
character when it carries no checksum.
_Avoid_: line (a **line** may hold no sentence), record, packet

**TAG block**:
The NMEA 4.10 metadata prefix carried before a sentence, between
backslashes and with its own checksum. A sentence may have several, and
a TAG block may stand with no sentence after it.
_Avoid_: tag prefix, header, TAG header

**Well-formed TAG block**:
A **TAG block** that is closed and holds, between its backslashes,
content with no `*` in it, then `*` and two hex digits. Its checksum need
not match.
_Avoid_: valid TAG block (a mismatched checksum is still well-formed)

**Malformed TAG block**:
A **TAG block** that is closed and is not a **well-formed TAG block**.
_Avoid_: invalid TAG block, malformed for an **unclosed TAG block**

**Unclosed TAG block**:
A **TAG block** with an opening backslash and no closing one.
_Avoid_: unterminated TAG block, TAG block that never closes

**TAG block field**:
One `code:value` pair of a **TAG block**, such as `s:r1` or
`c:1577836800`. Its code is the part before the colon.
_Avoid_: parameter, tag (a KLV item has one), field alone where a
field of a **sentence** or a **wire field** could be meant (a field
named by its code, "an `s:` field", is clear)

**TAG block run**:
The TAG blocks that stand one after another with nothing between them,
before a sentence or with none after them. A sentence has at most one.
_Avoid_: TAG block line (NMEA's "line" is also a tagged sentence), tag
run (in prose), TAG block group (a group is what `g:` links)

**Lone TAG block run**:
A **TAG block run** with no sentence after it: a line end or the end of
the frame follows its last backslash.
_Avoid_: TAG block line, TAG-only line, standalone TAG block

**Line**:
What NMEA 0183 4.10 calls a line: a **sentence** with its **TAG block
run** if it has one, or a **lone TAG block run**.
_Avoid_: record, TAG block line, line for a sentence with no run meant
(say **sentence**)

**TAG block group**:
The **lines** that the `g:` fields of their TAG blocks link, each giving
its line number, the total and the **group code**. A line of it may be a
**lone TAG block run**. Its first line is the one numbered 1.
_Avoid_: sentence group (a line of it may hold no sentence), TAG block
run (the TAG blocks of one line)

**Group code**:
The number in a `g:` field that tells one **TAG block group** from the
others of its sender.
_Avoid_: group id, group number

**Open group**:
A **TAG block group** whose lines have not all arrived. It opens on
its first line, so it holds at least that one.
_Avoid_: partial (an AIS message), pending group, incomplete group

**Talker**:
The two-letter code that opens a standard sentence and names the kind of
device that sent it; a proprietary `$P…` sentence has none.
_Avoid_: talker ID, source id, sender (a **sender** is a device)

**Sentence type**:
What follows the **talker** in the address of a standard **sentence**
(`GGA`), or the whole address of a proprietary one (`PSXN`). It names the
**layout** of the sentence's fields.
_Avoid_: formatter, sentence ID, message type (an AIS message has one)

**Fragment**:
One sentence carrying part of a multi-sentence AIS message. The first
fragment is the one numbered 1.
_Avoid_: part (reserved for Type 24 Part A/B), chunk, segment

**Reassembly**:
Joining the fragments of one AIS message, keyed by channel and sequential id.
_Avoid_: defragmentation, stitching

**Partial**:
A multi-fragment AIS message whose fragments have not all arrived. It
opens on its first fragment, so it holds at least that one.
_Avoid_: in-flight message, pending message, incomplete message

**Tagged message**:
An AIS message together with the **TAG blocks** of the **lines** that
carried it. A **fragment** whose line is in a **TAG block group** brings
those of the whole group.
_Avoid_: annotated message, message metadata, message with tags

**Discard**:
Giving up a **partial** or an **open group** before it completes, for
any cause: replacement, timeout, eviction, or a fragment or a line out
of order.
_Avoid_: drop, loss, eviction (one cause only)

**Discard record**:
The report of one **discard**: the cause and what was given up. For a
**partial**, the count of its fragments with its channel and sequential
id; for an **open group**, its **group code** and the lines it held.
_Avoid_: discard event, drop report

**Replacement**:
The discard of a **partial** because a new first fragment arrived on its
channel and sequential id, or of an **open group** because a new first
line arrived on its **group code**. A replacement frees the slot of what
it discards, so it causes no **eviction**.
_Avoid_: restart, interruption, overwrite

**Timeout**:
The discard of a **partial** or an **open group** that waited longer
than the age limit for its next fragment or line.
_Avoid_: expiry, time eviction, TTL (in prose)

**Eviction**:
The discard of the oldest **partial** or **open group** because every
slot was full when a new one opened.
_Avoid_: slot eviction, timeout (a different cause), drop

**Out of order**:
A fragment that is not the one reassembly expects next on its channel and
sequential id: its number is not the next one, its fragment count differs
from the partial's, or no partial is open for it. A repeated fragment is
out of order. A partial open on the key is discarded. A fragment numbered
1 is never out of order: it opens a partial, and replaces one open on its
key. A line of a **TAG block group** is out of order by the same tests on
its **group code**: its line number, its total, or no **open group** for
it; a line numbered 1 never is.
_Avoid_: duplicate fragment, repeated fragment (as a cause of its own),
sequence error

**Receiver**:
The device that hears AIS transmissions and writes them out as sentences,
giving each multi-sentence message its sequential id.
_Avoid_: station (a station transmits), source (a **sentence source**,
or a **TAG block field**)

**Sender**:
The device that wrote the bytes spoken of. Of a **wire field**, the one
that encoded it. Of a **line**, a device that wrote TAG blocks of it:
a **receiver**, or a relay, which adds its own after those it was sent.
The sender of the `g:` fields counts its own **group codes**.
_Avoid_: source (a **sentence source**, or a **TAG block field**),
station for the sender of a line (a station transmits)

**Sentence source**:
What is fed bytes and yields **sentences**, or **lines**, in one of the two
**source modes**; a **typed parser** wraps one. "Source" for short where no
device can be meant.
_Avoid_: framer, envelope parser as the name of one **sentence source**
(it names the whole envelope layer)

**Frame**:
The bytes a caller hands a **one-shot** source as one unit, delimited by the
transport or by the caller: a UDP datagram, or one line of line-delimited
input.
_Avoid_: datagram (one kind of frame), line (one kind of frame), packet

**Source mode**:
Whether a **sentence source** takes one **frame** at a time or buffers a
byte stream; chosen when the source is built. The modes are one-shot and
streaming.
_Avoid_: parser mode, runtime mode, dispatch mode

**One-shot**:
The source mode for framed transports whose every **frame** is one sentence,
such as single-sentence UDP datagrams. Each frame is answered for on its
own and never joins the next.
_Avoid_: single-shot, datagram mode, oneshot

**Streaming**:
The source mode for byte streams such as TCP or serial, and for datagrams
that carry more than one sentence: feeds carry any number of whole or
unfinished sentences and the source finds the boundaries.
_Avoid_: buffered mode, stream mode

**Unconsumed bytes**:
The bytes a **streaming** source was fed that no pull has yet stepped
past: not yielded, not reported in a fault, not skipped.
_Avoid_: pending bytes, buffered bytes (some of those are consumed)

**Attempt**:
The bytes a **streaming** source reads as one **line** that has begun:
from a `$`, a `!` or a backslash to the byte that completes the line or
ends it short. It is unfinished while no such byte has arrived.
_Avoid_: partial (a **partial** is an AIS message in reassembly),
candidate

**Maximum line length**:
The most bytes a **streaming** source lets a **line** run, from its first
byte to its last, the line end not counted. An **attempt** that has not
ended within it is a **message failure**, however the stream is split
into feeds. It bounds a line, never the bytes a source holds.
_Avoid_: buffer size, maximum buffer size, capacity

**Checksum policy**:
What a **sentence source** demands of a **sentence**'s checksum before it
yields the sentence: that it is there and matches, or that it matches when
it is there. Chosen when the source is built.
_Avoid_: strict, lenient (those words name iteration), relaxed, lax

**Typed parser**:
What wraps a **sentence source** and yields decoded messages in place of
**sentences**.
_Avoid_: parser wrapper

**Sentence decoder**:
What reads the fields of a **sentence** of one **sentence type** into its
message. A sentence of another type is a **message failure**.
_Avoid_: typed decoder (every decoder of a typed crate is one),
per-sentence decoder

**Own ship**:
The receiver's own AIS transmissions, framed as `!AIVDO`.
_Avoid_: ownship, self, local vessel

### Field state

**Field state**:
The decoded outcome of one wire field: a value, not available, sender error,
invalid, or over-range.
_Avoid_: reading, measurement, tri-state, three-way, slot

**Value**:
The field state holding a value the wire gave a meaning to and the decoder
accepted.
_Avoid_: valid, ok, present

**Sentinel**:
A reserved raw code that carries a status instead of a value.
_Avoid_: magic number, placeholder

**Not available**:
The field state meaning the sender supplied no value for the field, by
sentinel code, empty 0183 field, omitted optional KLV tag, or a payload or a
sentence that ends before the field.
_Avoid_: unknown, invalid, missing, null, absent

**Sender error**:
The field state for a sentinel meaning the sender knows it has no usable
value: a failed sensor or an unrepresentable reading. An out-of-range code
with no known bound is a sender error, not over-range.
_Avoid_: error indicator (MISB's wording for one case), flagged, fault (a
**fault** is structural)

**Invalid**:
The field state for a wire field the decoder could not give a meaning: a
number inside the field's width the spec leaves undefined, or bytes from
which no one such number can be read (unparsable text, a wrong-length tag,
a **repeated tag**).
_Avoid_: rejected, malformed (reserved for sentence framing), corrupt

**Range failure**:
A 0183 **wire field** or **paired field** whose text reads as a number its
quantity cannot have: a latitude beyond 90°, a heading beyond 360°, an hour
above 23. The field is **invalid**.
_Avoid_: over-range (a field state), out-of-range (said of a sentinel code)

**Over-range**:
The field state for a sentinel meaning the true value is at or beyond a
known bound the field carries, so the decoded number is that bound (speed
102.2 kn or more, altitude 4094 m or more). Carries information; not
available does not.
_Avoid_: saturated (past-end bit reads), floor (the shortest length a decoder
takes), clamped, capped

**Raw code**:
The undecoded wire integer the sender-error and invalid states retain: an
AIS bit field's integer, a KLV count, a 0183 letter's byte value or the GGA
quality digit.
_Avoid_: wire value, magic number, raw (alone, in prose; fine as an
accessor name)

**Wire field**:
One encoded item as the wire carries it: an AIS bit span, a comma-delimited
0183 field, a KLV tag. The unit at which a field state is assigned; a struct
that groups several wire fields has no state of its own, unless the fields
form a paired field.
_Avoid_: slot, element, sub-field (for a wire field inside a grouping)

**Paired field**:
Two adjacent 0183 wire fields that together encode one quantity, a magnitude
and its sign letter, such as latitude with its `N`/`S` hemisphere or magnetic
variation with its `E`/`W` direction. The magnitude carries no sign of its
own: the letter alone gives the direction. The pair receives one field state;
a half-filled pair is invalid, not not available.
_Avoid_: composite field, coordinate pair (in prose), hemisphere field (for
the pair)

**Defined field**:
A 0183 wire field whose content the sentence definition fixes to one
constant, such as the `T` after the heading of HDT or the `M` after the GGA
altitude. It qualifies the number before it, which is a value only beside
that letter, and has no field state of its own. The two are not a **paired
field**: a sender with no number writes the letter all the same.
_Avoid_: unit letter (the `T` and `M` of a heading or a course name a
reference), fixed field (the standard's fixed field has a fixed length),
constant field

**Plain field**:
A wire field the sender cannot put in any state but value, such as a one-bit
flag, the **repeat indicator** or an opaque bit block, so it is decoded
without a field state.
_Avoid_: raw field, bare field, flag (as a category)

**Value type**:
A type that is complete by what it is, so it never gains a field: a time
of day, a date, the dimensions of a hull, an ETA, a manufacturer ID. A
caller builds one and takes one apart. A sentence or a **message body** is
not one: its standard can add a field to it later.
_Avoid_: value object, plain struct, composite type

**Status field**:
A field whose value qualifies other fields in the same message rather than
measuring anything, such as the 0183 `A`/`V` data status or GGA fix quality.
A void status does not change the field state of the fields it qualifies.
_Avoid_: flag field, validity field

**Status-carrying field**:
A numeric field whose code space also carries defined statuses, such as
the AIS timestamp (61–63: manual input, dead reckoning, inoperative) or rate
of turn (±127: turning with no indicator). A status is a value of the field,
not a field state; only the not-available code is a field state.
_Avoid_: mixed field, sentinel field

**Message failure**:
A parser or decoder result that reports an error instead of a message. The
causes are structural: the input could not be framed, its checksum did not
verify, it is not a sentence or a payload the decoder takes, the fields around
an AIS payload or its armor are malformed, its layout differs from what the
decoder expects, a mandatory field is absent, a KLV set repeats Tag 1 or
Tag 2 or does not end with Tag 1, a KLV **packet** has an item that runs
past the end its **outer length** declares or has bytes after that end, a
**fragment** arrived **out of order**, a **partial** was discarded, a
**line** cannot join its **TAG block group**, an **open group** was
discarded, or a **line** ran past the **maximum line length**. A field's
value never causes one.
_Avoid_: decode error (the Rust type), rejection, drop

**Fault**:
A structural defect of an input that causes a **message failure**. An
input may hold several, and the result reports one of them.
_Avoid_: error (the Rust type), violation

**Fault order**:
The order that decides which **fault** an input that holds several
reports: the first in it.
_Avoid_: precedence, priority, error order

**Layout**:
The field count or bit length a decoder expects of a message. Fewer than
the floor fails the message; more is ignored.
_Avoid_: schema, format, shape (reserved for the Rust type of a field)

**Floor**:
The shortest bit length or field count at which a message's **layout** is
still identifiable, taken from traffic seen in the wild rather than the
standard's table. Fields past the transmitted end are not available; a text
field keeps the whole characters transmitted and loses only the partial one.
_Avoid_: minimum length, table length, nominal length

**Packet**:
One top-level KLV unit on the wire: the 16-byte **key**, the **outer
length** and the value that length covers. One unit of the transport, a
UDP datagram or a PES payload, may hold several back to back, of
different keys. `marlin_klv::decode` takes a packet whose key is the UAS
Datalink one, where the value is the items of a MISB ST 0601 local set.
_Avoid_: datagram, frame (the transport's unit)

**Key**:
The 16-byte SMPTE universal label that starts a **packet** and names the
set it carries. Every key begins `06 0E 2B 34`.
_Avoid_: universal label, UL, label

**Outer length**:
The BER length after a **packet**'s key. It declares where the packet's
value ends.
_Avoid_: set length, total length

**Item**:
One **tag**, its length and its value in a local set.
_Avoid_: TLV, triplet, element, field (what the decoder returns)

**Tag**:
The number that names an **item** of a local set. On the wire a tag below
128 is one byte and a larger one is two or more.
_Avoid_: key (a **packet** has one), local tag, tag byte, multi-byte tag
(say "a tag of 128 or above")

**Framing order**:
The item order `marlin_klv::encode` emits: Tag 2, Tag 65, the scaled tags in
ascending tag order, then the items kept as bytes in their original order
(unknown tags, a wrong-length tag, every occurrence of a **repeated tag**),
Tag 1 last. A decoded packet already in framing order re-encodes to its
source bytes; any other order re-encodes to the same set in different bytes.
`decode` requires only the end of that order: Tag 1 is the final item.
_Avoid_: canonical order, item order, wire order (for the output)

**Single-use tag**:
A tag MISB ST 0601 allows at most once in a local set. Every tag the
decoder reads into a field is one, and so is the checksum (Tag 1).
_Avoid_: unique tag, single tag

**Repeated tag**:
A **single-use tag** that occurs more than once in one local set, whatever
its occurrences hold. A field that carries a **field state** is **invalid**
when its tag is repeated; a repeated Tag 1 or Tag 2 is a **message
failure**.
_Avoid_: duplicate tag, duplicated tag, multiple

**Turn indicator (TI)**:
The onboard rate-of-turn sensor behind the ROT field. Codes ±127 mean "turning
right/left at more than 5° per 30 s (no TI available)": a status, not a rate.
_Avoid_: ROT sensor, gyro

**Timestamp**:
The UTC second of a report's position fix. A status-carrying field: 60 is
not available, 61–63 are positioning-system statuses (manual input, dead
reckoning, inoperative).
_Avoid_: time stamp, UTC second

**UTC date and time**:
The date and time of day a **base station report** carries: a year, month,
day, hour, minute and second, each a **wire field** with its own **field
state**. A **value type**.
_Avoid_: timestamp (the second of a position fix), datetime, UTC time (a
**UTC time** is a time of day in 0183)

**UTC time**:
The time of day a 0183 sentence carries: an hour, minute, second and
millisecond. A **value type**.
_Avoid_: timestamp (an AIS field), UTC (alone)

**UTC date**:
The calendar date an RMC sentence carries: a day, month and two-digit
year. A **value type**.
_Avoid_: datestamp

**Radio status**:
The communication-state tail of a position report or a **base station
report**: the SOTDMA/ITDMA
slot-allocation bits, with the selector bit where the message has one.
_Avoid_: communication state (ITU's wording), sync state

**Navigational status**:
What a vessel reports it is doing, as a Class A position report and an
**AIS satellite message** carry it: under way, at anchor, moored and so
on. NMEA 0183 gives the same name to the last field of an RMC, which
grades the fix as safe, caution, unsafe or not valid; prose names that
one with its sentence, "the navigational status of an RMC".
_Avoid_: navigation status (fine in identifiers)

### Stations and reports

**Class A / Class B**:
Shipborne AIS equipment classes. Class A reports with Types 1–3 and 5 and answers
a Type 24 interrogation with Part B; Class B reports with Types 18, 19 and 24.
Class A and Class B "SO" stations also send Type 27.

**Part A / Part B**:
The two halves of the Type 24 static data report, sent as separate messages,
often minutes apart.
_Avoid_: fragment, 24A/24B in prose (fine in identifiers)

**Part number**:
The two bits of a Type 24 payload that say which part it is: 0 for **Part A**,
1 for **Part B**. 2 and 3 are reserved.
_Avoid_: part code, part ID

**Vendor ID**:
The seven characters of text that editions 2 and 3 put in the 42-bit
identification field of **Part B**.
_Avoid_: vendor string, manufacturer ID (for this reading)

**Manufacturer ID**:
The same 42 bits as edition 4 and later read them: a three-character
mnemonic code of the manufacturer, a unit model code and a unit serial
number. A station does not say which reading it sends.
_Avoid_: vendor ID (for this reading), vendor identification

**Auxiliary craft**:
A craft tied to a mother ship, MMSI `98MIDxxxx`. Its Part B extent carries
the mother ship's MMSI instead of dimensions.
_Avoid_: tender, daughter craft

**Mother ship**:
The parent vessel of an auxiliary craft.
_Avoid_: mothership in prose (fine in identifiers), parent vessel

**Extent**:
The 30-bit dimension field of Types 5, 19, 21 and 24 Part B: distances from the
reported position to bow, stern, port and starboard. In an auxiliary craft's Part B
it holds the mother ship's MMSI instead.
_Avoid_: size, footprint

**Ship type**:
The ITU-R M.1371-6 Table 51 code of Types 5, 19 and 24 Part B, 1 to 99: a
**ship category**, and for some codes a **hazard category** or a **ship
subtype**. Code 0 and the codes above 99 are not ship types.
_Avoid_: ship and cargo type (ITU's wording), vessel type, cargo type

**Ship category**:
What a **ship type** says the ship is (a passenger ship, a cargo ship, a
tanker, a pilot vessel) or is engaged in (fishing, towing, dredging).
Every ship type has exactly one.
_Avoid_: ship class (Class A / Class B is the equipment), vessel type, kind

**Hazard category**:
The IMO hazard or pollutant category (X, Y, Z or OS) of what a ship carries,
which a **ship type** can state for a wing-in-ground vessel, a high-speed
craft, a passenger ship, a cargo ship, a tanker and the other ships.
_Avoid_: cargo type, cargo class, hazard class, category A–D (earlier editions)

**Ship subtype**:
What a **ship type** says of the ship within its **ship category**: an ice
breaker among special purpose ships, a cruise ship among passenger ships, a
container ship among cargo ships. A ship type states a subtype or a hazard
category, never both.
_Avoid_: sub-category, ship detail, variant

**Edition**:
One numbered publication of Recommendation ITU-R M.1371, which replaces
the one before it: edition 6 is M.1371-6.
_Avoid_: version (the wire field's word), revision, release

**AIS version indicator**:
The **plain field** of Type 5 in which a station declares the
**edition** it complies with. Its last code reads as edition 6 or later.
_Avoid_: protocol version, AIS version (fine in identifiers)

**Transmit power**:
Whether a station transmits at high or low power, as Types 1 to 3 and
Type 18 report it. A **plain field**. A station built before edition 6
sends the code for high power whatever its power.
_Avoid_: power level, output power, tx power

**VDES capabilities**:
Which parts of the VHF data exchange system (VDES, Recommendation ITU-R
M.2092) a station declares it supports beyond AIS, in Type 24 Part B. A
**plain field**. A station built before edition 6 sends the code for AIS
only.
_Avoid_: VDES support, VDES flags

**Base station report**:
The **message body** of Types 4 and 11: a UTC date and time, the position
of the station that sent it and its **transmission control**. A base
station sends Type 4 on a schedule; a mobile station sends Type 11 only in
answer to an inquiry.
_Avoid_: UTC and date response (for the body: it is ITU's name for a Type
11 alone), UTC report, base station message

**Transmission control**:
Whether a base station asks the Class A stations in its coverage area to
send the **AIS satellite message**, Type 27, or to stop sending it, as a
**base station report** carries it. A **plain field**. A station built
before the standard had Type 27 sends the code for stop.
_Avoid_: long-range control (edition 5's wording), Message 27 flag,
satellite flag

**AIS satellite message**:
The **message body** of Type 27: the position, speed, course and
navigational status of a Class A or Class B "SO" station, with its
**position latency**, in a payload short enough for a satellite to
receive. It has no **timestamp**: the receiver supplies the time.
_Avoid_: long-range broadcast message (its name before edition 6, and
written only to say so), long-range position report, satellite position
report (it is not the position of a satellite), satellite broadcast
message

**Position latency**:
Whether the position in an **AIS satellite message** is less or more
than 5 seconds old. A **plain field**.
_Avoid_: GNSS flag (the name gpsd and libais give the bit, which libais
inverts), position age, latency flag

**SAR aircraft**:
A search-and-rescue aircraft reporting via Type 9, MMSI `111MIDxxx`. Reports
altitude; has no heading, rate of turn or navigational status. Edition 6
also lets an aircraft engaged in other safety-related communications send
Type 9, and the term covers that station too.
_Avoid_: aircraft (too broad), helicopter

**Aid to Navigation (AtoN)**:
A buoy, beacon, light or other mark reporting via Type 21, MMSI `99MIDxxxx`.
ITU-R M.1371-6 Table 72 groups AtoN types 5–19 as fixed and 20–31 as
floating; types 0–4 (not specified, reference point, RACON or MAtoN, fixed
structure, emergency wreck marking buoy) belong to neither group.
_Avoid_: buoy (one kind of AtoN), navaid, beacon (one kind of AtoN)

**Mobile AtoN (MAtoN)**:
An AtoN that moves. Edition 6 adds it and gives it AtoN type 2, which it
shares with the RACON. Table 85 of edition 6 gives the mobile AtoN types
32 to 50 as well, which only the 7-bit field of Type 28 can carry.
_Avoid_: moving AtoN, drifting AtoN (a drifting one is **off-position**)

**Virtual AtoN**:
An AtoN with no physical object: a position broadcast on its behalf. Has
zero dimensions.
_Avoid_: synthetic AtoN, phantom

**Off-position**:
An AtoN reporting a position outside the zone set when it was installed.
A floating AtoN has drifted; for a fixed AtoN it is a suspected GNSS
anomaly.
_Avoid_: adrift, displaced

**AtoN status**:
The 8-bit status byte of an AtoN report; its layout is regional and not part of
ITU-R M.1371.
_Avoid_: regional, regional reserved

**Name extension**:
The optional characters that follow an AtoN's 20-character name on the
wire. They continue the name or, when they start with `@@@`, give the
AtoN's **label**.
_Avoid_: extended name, name part 2

**Label**:
The text an AtoN report asks a display to show in place of its name, sent
as a **name extension** that starts with `@@@`.
_Avoid_: display name, alias, short name

**Message body**:
The decoded fields of an AIS message, all but the two held outside it for
every message type: whether the message is **own ship**, and the **repeat
indicator**. A message type that is not decoded has a body that keeps its
payload as sent.
_Avoid_: payload (for the decoded fields), content, inner message

**Message type**:
The number in the first six bits of an AIS payload, 0 to 63. It names the
**layout** of the payload; Type 24 has two, told apart by its **part number**.
_Avoid_: message ID (ITU's wording), msg type (in prose), type tag (the
Python string)

**Body decoder**:
What reads the bits of an AIS payload of one **message type**, or of one part
of Type 24, into its **message body**. A payload of another message type, or
of another part, is a **message failure**.
_Avoid_: per-type decoder, typed decoder, payload decoder

**Repeat indicator**:
How many times a message has been relayed by a repeater station, 0 to 3,
carried by every message type; 3 also tells repeaters not to relay it again.
A **plain field**.
_Avoid_: repeat count, hop count, repeat (alone, in prose)

### Python bindings

**Binding class**:
The Python class a Rust type is exposed as, such as `marlin.ais.PositionReportA`.
One per message struct, value type, coded enum, parser, or tool.
_Avoid_: mirror, wrapper class, Py class

**Property**:
A named value a **binding class** gives its reader, such as `Gga.altitude_m`:
most often the **field state** of one **wire field**. A property is not a wire
field: one can hold a **paired field**, and one can be worked out from several
wire fields, as a PSXN roll angle can be.
_Avoid_: field (a field is a **wire field**; a **dataclass mirror** has
fields of its own), attribute (what an error holds), getter, member (an
enum has members)

**Dataclass mirror**:
The frozen dataclass in `marlin.dataclasses` that has a field for each
**property** of a binding class, with an enum as a plain integer, a
**ship type** as its code, and a field state as the mirror of its variant
class.
_Avoid_: mirror (alone), dataclass copy, attribute (a mirror has
fields), field alone for a field of the mirror (a field alone is a
**wire field**)

**Variant class**:
The Python class of one state of a binding-class sum type, nested under the
type's class and matched by `isinstance` or `match`: `FieldState.Value`,
`RateOfTurn.NoIndicator`. A field state is read through its variant class,
never through a sentinel value.
_Avoid_: subclass, nested class, case class

**Body class**:
The binding class of a **message body**, such as `PositionReportA`. One body
class may serve several message types.
_Avoid_: body type, variant (for the class), message class

**Type tag**:
The string by which an AIS message of the Python bindings names the kind of
its body: `"type1"`, `"type24a"`, `"other"`. It tells apart messages whose
bodies share one binding class, as Types 1, 2 and 3 do. It is not the message
type: Type 24 has two type tags, one for each part, and every message type
that is not decoded has `"other"`.
_Avoid_: message type (for the string), type name, discriminator, tag (alone)

**Lenient iteration**:
Iterating a parser, or the **packets** of a buffer, so that each message
failure is skipped, not raised. The default.
_Avoid_: swallow mode, tolerant iteration

**Strict iteration**:
Iterating a parser, or the **packets** of a buffer, so that the first
message failure is raised.
_Avoid_: raising mode

**Clock mode**:
Who advances the clock that the age limits of a parser are measured
against: the parser, which reads the system's monotonic clock at each
pull that uses an age limit (auto), or the caller, by ticking it
(manual). Chosen when the parser is built. A choice of the Python
bindings alone: a Rust caller always ticks.
_Avoid_: clock source, time source, timing mode

**Unsupported variant**:
A Rust variant the bindings have no member for. It is a bug in the
bindings, not a message failure. The bindings raise for it and never
read it as another member.
_Avoid_: other, unknown variant, fallback, stand-in
