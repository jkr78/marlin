# Architecture

## Public structs

A public struct whose fields can grow with a revision of its standard or
with wider coverage (a sentence, a message body, the ST 0601 local set,
the envelope, the AIVDM wrapper) is `#[non_exhaustive]`, so a later
version can add a field. A closed value type such as `UtcTime` is not. A
struct that a public function takes as input can still be built outside
its crate, through a `new` that takes what has no default. The workspace
denies `clippy::exhaustive_structs`, so each new public struct makes the
choice where it is declared. A variant with named fields follows the
same rule and carries the attribute itself; no lint reads a variant, so
that one is held at review. ADR-0013 has the rule, the structs and
variants on each side of it and the options weighed.

## Numeric names

A public field, getter or parameter that is a primitive number in one
fixed unit ends in a short token for that unit: `_deg`, `_m`, `_kn`,
`_kmh`, `_mps`, `_s`, `_min`, `_ms`, `_us`. The token is the last word,
and the words before it follow the field's own standard. A typed value
(`Timestamp`, `UtcTime`), a name that is itself the unit, a count, a
number with no unit and a value whose unit the crate does not fix (the
TTM `distance`) carry none. The Python bindings use the same names.
ADR-0014 has the rule, the exemptions and the options weighed.

A decoded floating-point number is an `f64`, and the decoder computes
it in `f64`: a field sent as a decimal holds the `f64` nearest that
decimal, and a computed one is not rounded. ADR-0027 has the reason
and the options weighed.

## Spelling

A name and the prose around it take the spelling of the standard they
belong to. marlin-ais is British, as ITU-R M.1371 is: `draught_m`,
`ManoeuvreIndicator`. marlin-nmea-envelope, marlin-nmea-0183 and
marlin-klv are American, as NMEA 0183 and MISB ST 0601 are:
`DistanceUnits::Kilometers`, `frame_center_latitude_deg`. A module of
the Python bindings follows its crate, and everything that belongs to
no standard is British. A glossary term and a proper name keep their
own spelling. `just spell-check` runs a spell checker once for each
dialect. ADR-0020 has the rule, its edge cases and the options weighed.

## marlin-field

Leaf crate holding the field state type every decoder re-exports:
`FieldState<T>`, `Kind`, `RawCode` and `Invalid`, flat at the root with
no other public item. It is `#![no_std]` **without** `alloc`, unlike the
decoder crates: the type holds no heap data of its own, and a
`FieldState<String>` works because the caller supplies the `T`. It has no
dependencies. `marlin-nmea-0183`, `marlin-ais` and `marlin-klv` depend on
it and re-export the four items from 0.3.0; `marlin-nmea-envelope` does
not depend on it, since the envelope yields raw sentences and assigns no
field a state. The decision and the per-crate consequences are ADR-0008.

### Surface

```rust
pub struct RawCode(pub i64);
pub enum Invalid { Undefined(RawCode), Unparsable }
pub enum Kind { Value, AtLeast, NotAvailable, SenderError(RawCode), Invalid(Invalid) }
pub enum FieldState<T> { Value(T), AtLeast(T), NotAvailable, SenderError(RawCode), Invalid(Invalid) }

impl Kind { fn name(&self) -> &'static str }
impl<T> FieldState<T> {
    fn value(self) -> Option<T>;            // Value only
    fn value_or_bound(self) -> Option<T>;   // Value or AtLeast
    fn kind(&self) -> Kind;
    fn map<U>(self, f: impl FnOnce(T) -> U) -> FieldState<U>;
    fn as_ref(&self) -> FieldState<&T>;
    fn as_mut(&mut self) -> FieldState<&mut T>;
}
impl<T> From<T> for FieldState<T>;          // T → Value(T)
```

All four types derive `Debug, Clone, Copy, PartialEq, Eq, Hash`, bounded
on `T` by the derive itself, so `FieldState<f64>` has `PartialEq` but no
`Eq` or `Hash`. Deliberately absent: `Default` (no fabricated value),
`#[non_exhaustive]` (clients match exhaustively), `Display` (rendering is
client presentation), `PartialOrd`/`Ord` (variant order is not a ranking),
`serde` (no consumer yet), `From<Option<T>>` (`None` would silently mean
not available where invalid was meant), predicates and `Option`
combinator duplicates (`value()` reaches them in one call), and any
decoder-side construction helper (the three decoders map code spaces
three ways).

### `Kind::name()`

The one table of state names. The Python `kind` property prints the
same strings, so logs from both languages agree.

| `Kind` | `name()` |
| --- | --- |
| `Value` | `value` |
| `AtLeast` | `at_least` |
| `NotAvailable` | `not_available` |
| `SenderError(_)` | `sender_error` |
| `Invalid(_)` | `invalid` |

## marlin-klv

`#![no_std]` + `alloc` crate: a MISB ST 0601 (UAS Datalink Local Set)
KLV encoder/decoder. Unlike `marlin-nmea-0183` and `marlin-ais`, it does
not depend on `marlin-nmea-envelope`: KLV is not NMEA-framed, so there's
no shared envelope layer to sit on. Its only marlin dependency is
`marlin-field`, from 0.3.0, as the `marlin-field` section above says.

### Modules

- `ber` — BER length codec (short and long form) and big-endian
  fixed-width readers.
- `scale` — MISB ST 0601 legacy linear scaling (not ST 1201 IMAPB;
  those are newer tags, out of scope today). The decode half partitions
  each signed width's count into the ST 0601 sentinel, read as a sender
  error with its raw code, or a scaled value; the encode half turns a
  range-checked engineering value back into a count.
- `tags` — macro-driven registry of the 20 scaled tags. Each
  `scaled_tags!` entry expands to that tag's encode arm, its
  decode-dispatch arm and its `TAGS` row.
- `checksum` — BCC-16 (Tag 1) running-sum checksum.
- `error` — `KlvDecodeError` (non_exhaustive, `Clone`): the faults
  that fail a decode, of four kinds: the framing, the Tag 1 checksum, a
  repeated Tag 1 or Tag 2, the mandatory Tag 2 timestamp.
  `KlvEncodeError`
  (non_exhaustive, `Clone`): a field state the tag cannot carry, a value
  outside the tag's range or NaN. `KlvSplitError` (non_exhaustive,
  `Clone`): the bytes of a buffer that `packets` could not frame, each
  variant with the span it covers.
- `packets` — the step before `decode` for a buffer that holds several
  packets. Owns `packets`, `Packets` and `Packet`. Uses `ber` for the
  outer length and reads nothing of `st0601`.
- `st0601` — the encode/decode orchestrator. Owns `St0601` and
  `St0601::new`, `UAS_LS_KEY`, `encode`, `decode`, `precision_timestamp_us`,
  and (behind the `bytes` feature) `encode_to_bytes`. Composes `ber` +
  `scale` + `tags` + `checksum`.

### Data model

`St0601` holds engineering units. Every scaled tag is a `FieldState<f64>`
in degrees, metres or metres per second, named for its unit
(`sensor_latitude_deg`, `slant_range_m`, `platform_true_airspeed_mps`);
`version` is a `FieldState<u8>`; `timestamp_us` is a plain `u64`, the
one mandatory field. No wire counts are stored: count → `f64` → count is
exact for every count in each tag's width, so nothing is lost.
`St0601::new(timestamp_us)` is the constructor, with every optional
field `NotAvailable` and `unknown` empty; there is no `Default`, and a
field is assigned directly (`set.sensor_latitude_deg = 60.1768.into()`).

The states a tag can be in:

- An omitted tag is `NotAvailable`, the only not-available source.
- The ST 0601 sentinel on a signed tag (`i16::MIN` on Tags 6 and 7,
  `i32::MIN` on Tags 13, 14, 19, 23, 24, 40 and 41) is
  `SenderError(RawCode)` with the raw code. This is the only
  sender-error source in the suite, and the only place a wire count
  survives: a client that wants counts calls `encode`.
- A known tag with the wrong wire length (Tag 65 included) is
  `Invalid(Unparsable)` on its field, and its bytes are kept in
  `unknown`.
- A scaled tag or Tag 65 that occurs more than once in a set is
  `Invalid(Unparsable)` whatever its occurrences hold, and every
  occurrence is kept in `unknown` in wire order. ST 0601 lets a set
  carry each of them once (requirement ST 0601.13-24) and gives a
  receiver no rule for a set that breaks it, so the decoder does not
  pick an occurrence (ADR-0016). In `unknown`, such a tag that is there
  once had the wrong length; more than once, it was repeated.
- `AtLeast` and `Invalid::Undefined` are unreachable on every ST 0601
  tag.

Unrecognised tags round-trip verbatim through
`St0601::unknown: Vec<(u32, Vec<u8>)>`, preserved in wire order. A tag
is a BER-OID number, one byte below 128 and two or more above, read
strictly into a `u32` (ADR-0029): one with a leading `0x80` byte, or
above `u32::MAX`, is `BadTag`, and `encode` writes a tag in the fewest
bytes.
`unknown` is unvalidated: a typed tag pushed there by hand, beside a
field that holds a value or a sender error, is emitted twice and decodes
as invalid, and a Tag 1 or Tag 2 pushed there encodes to a packet
`decode` refuses.

### Invariants

- **Round-trip.** `decode(encode(set)) == set` for every set `decode`
  produces (fuzz-asserted on `klv_decode`), and `encode(decode(b)) == b`
  for every decodable packet `b` whose items already sit in the framing
  order below. The items of a known tag with an unexpected wire length,
  and of a repeated tag, count there with the unknown tags: after the
  scaled tags, in their original order. A packet in any other item order
  that ends with Tag 1 decodes to the same set but re-encodes in framing
  order, so its bytes differ. A hand-built set is not
  covered: `Value` quantises to the tag's resolution.
- **A field's value never fails the set.** `decode` fails only for a
  fault, a structural defect of the input, of four kinds: the framing,
  the Tag 1 checksum, a repeated Tag 1 or Tag 2 (ADR-0016), and the
  mandatory Tag 2 timestamp. An input with several faults reports one
  of them, and the fault order that picks it is stated in one place:
  the `# Errors` section of `decode`'s doc. The checksum is the one in
  the final item and covers every byte before its value, an earlier
  Tag 1 included, so no item is decoded into a returned set without a
  checksum over it. `precision_timestamp_us` stops at the first Tag 2
  and checks no checksum and no repeat; the `# Errors` section of its
  own doc says what it fails for.
- **One packet.** The input to `decode` and to `precision_timestamp_us`
  is exactly one packet (ADR-0017). Bytes after the end the outer
  length declares are `TrailingBytes`, a second packet included, and an
  item whose tag, length octets or value run past that end is
  `ItemOverrun`.
  `Truncated` is left for an input shorter than the key or the outer
  length demands.
- **Several packets in one buffer.** `packets` splits a buffer into its
  packets before `decode` (ADR-0018). It reads the key and the outer
  length of each and no item, so it yields every packet whatever its
  key, and a packet that fails `decode` does not lose the ones after
  it. Bytes it cannot frame are yielded as a `KlvSplitError` that
  covers them, and the walk goes on after them; its doc states where
  each scan starts and where each span ends. The items tile the buffer.
  A caller that reads a stream in chunks stops at the first `Truncated`
  and carries its bytes over, since a value may hold a whole packet of
  its own and the walk past a `Truncated` would yield it; the doc has
  the rule.
- **Fallible encode.** Every state `decode` can produce re-encodes: a
  `Value` as its range-checked count, `NotAvailable` as an omitted tag,
  `SenderError` as the tag's own sentinel, `Invalid(Unparsable)` as
  nothing for the typed tag while `unknown` carries the bytes. Every
  other state (`AtLeast`, `Invalid(Undefined)`, a `SenderError` whose
  code is not the tag's own sentinel or that sits on an unsigned tag or
  Tag 65) is `KlvEncodeError::Unencodable`. A `Value` outside the tag's
  engineering range, inclusive at both ends and checked before
  rounding, or NaN, is `KlvEncodeError::OutOfRange`; nothing is pulled
  into range. On `Err` the output buffer is untouched.
- **Framing order.** Tag 2 first, then Tag 65 (version) if present,
  then the scaled tags in ascending tag order, then preserved unknown
  tags in original order, then Tag 1 (checksum) last. `encode` always
  emits this order. `decode` requires only its end, Tag 1 as the final
  item, and reads the other items in any order.

### no_std rounding

Encoding rounds engineering values to the nearest wire count with
`libm::round` (round-half-away-from-zero), since `f64::round` isn't
available in `core` under `no_std`. `libm` is a plain dependency, not
feature-gated.

### Optional `bytes` feature

`encode_to_bytes` (behind the `bytes` feature) encodes directly into a
`bytes::Bytes`, for callers that hand ownership downstream instead of
taking a `Vec<u8>`.

## marlin-nmea-envelope

`#![no_std]` + `alloc` crate that frames NMEA 0183 input: it finds the
sentences, checks the checksum as the checksum policy of the source
asks, splits the fields and reads the NMEA 4.10 TAG blocks. It decodes
no sentence type and depends on no other `marlin` crate.

```text
bytes → OneShot | Streaming → Line → RawSentence, or a lone TAG block run
```

### Modules

- `one_shot`, `streaming` — the two sources. `OneShot` takes one frame
  for each pull; `Streaming` buffers a byte stream and scans it for
  lines, none longer than its maximum line length (ADR-0024). Each has
  `feed`, `next_sentence` and `next_line` as inherent methods; its `SentenceSource` impl calls the first two and its
  `LineSource` impl the third, for code that is generic over the
  source.
- `source` — the two traits, `SentenceSource` and `LineSource`, that
  code generic over the source bounds on.
- `parser` — the one parser core both sources call for a line.
- `checksum_policy` — `ChecksumPolicy`, what a source demands of a
  sentence's checksum: `Required`, the default, or `Optional`, which
  yields a sentence that has no checksum and marks it so. A checksum
  that is there must match under both. A source takes the policy when
  it is built; `parse` and `parse_line` take none and require the
  checksum (ADR-0023).
- `lib` — `Parser`, the enum of the two sources for a source mode
  chosen at runtime (ADR-0005), which implements both traits as they
  do, and the `parse` and `parse_line` functions for one frame held
  elsewhere.
- `sentence`, `line` — `RawSentence`, and `Line`: a sentence with its
  TAG block run, or a lone TAG block run.
- `tag_block`, `grouping` — `TagBlock`, the run `TagBlocks`, and
  `Grouping`, the value of a `g:` field. A TAG block checksum that
  mismatched is reported and rejects nothing (ADR-0006).
- `group` — `TagBlockGroupAssembler`, with the `TagBlockGroup` it
  returns and the `DiscardedGroup` it queues.
- `error` — `EnvelopeError` for what parsing yields, and
  `EnvelopeGroupError` for a line that cannot join its group.

### TAG block groups

A source links no lines. `TagBlockGroupAssembler` links the lines of a
TAG block group for a caller that feeds it every line, and returns the
group whole with its last line; a line with no `g:` field is answered
as not grouped and is not copied. A `TagBlockGroup` reads `s:` and `c:`
across its lines, so a sentence of it has the ones that were sent on
another line. The decision and the options turned down are
[ADR-0019](adr/0019-a-tag-block-group-is-held-whole-and-its-discard-hands-the-lines-back.md).

- A group is known by its group code alone, so one assembler takes the
  lines of one sender.
- The lines of a group arrive in order, and a first line on a code that
  has a group open replaces it, unless the line gives a total above the
  limit on the lines of one group. The rustdoc of the assembler has the
  rule and the three errors of a fed line.
- Two limits are set at construction, on the open groups and on the
  lines of one group. Timeout is opt-in and the caller advances the
  clock with `tick(now_ms)`, as for `AisReassembler` (ADR-0004).
- A discarded group is a queued `DiscardedGroup` with its cause and the
  lines it held, and every line fed is accounted for. The caller drains
  the queue after every feed and every tick.
- `AisFragmentParser::next_tagged_message` in `marlin-ais` feeds an
  assembler of its own (ADR-0022). `next_message` there and the parser
  of `marlin-nmea-0183` pull sentences and use none.

## marlin-nmea-0183

`#![no_std]` + `alloc` crate of typed decoders for standard and
proprietary NMEA 0183 sentences. It sits on `marlin-nmea-envelope`,
which frames the sentence, checks the checksum as the checksum policy
of the source asks and splits the fields; it does not depend on
`marlin-ais`. The crate has no checksum policy of its own: the caller
sets it on the source the parser wraps (ADR-0023).

```text
bytes → marlin-nmea-envelope → RawSentence → decode → Nmea0183Message
```

### Modules

- `sentences` — one module per sentence type, each with a public
  `decode_*` function and a field-count floor (`GGA_MIN_FIELDS` and so
  on), plus `status` (the `A`/`V` data status shared by RMC and GLL)
  and `utc_time` (`UtcTime`, `UtcDate` and their `FromStr` impls). A
  sentence decoder takes a sentence of its own sentence type and no
  other, compared as the dispatcher matches it.
- `message` — `Nmea0183Message`, the typed enum `decode` returns.
  Unknown sentence types are `Unknown(RawSentence)`, never an error.
- `parser` — `Nmea0183Parser<P>` runs the envelope and the dispatcher
  in one `feed` / `next_message` loop over any `SentenceSource`. For a
  source mode chosen at runtime it wraps the envelope's `Parser` enum,
  which the crate re-exports (ADR-0005). `with_options` takes the
  `DecodeOptions`.
- `util` — the crate-private producers every decoder reads a field
  through: `number`, `angle_360`, `code`, `text`, `paired` (with the
  `latitude`, `longitude` and `signed_ew` wrappers),
  `with_defined_field` and `reference_target`. Each maps one wire
  field, one paired field, or a number and its defined field, to a
  `FieldState`. Beside them `optional` hands out the bytes of a
  trailing field that a short sentence may omit.
- `error` — `Nmea0183DecodeError` (`non_exhaustive`), with
  `NotEnoughFields` and `WrongSentenceType`, and `Nmea0183Error`, the
  parser's umbrella over it and the envelope's `EnvelopeError`. A
  sentence decoder called directly returns `WrongSentenceType` for a
  sentence of another sentence type; `decode` and the parser pick the
  decoder by the sentence type and never return it.

### Field state

Every decoded field but `talker` is a `FieldState<T>` (ADR-0008). An
empty field is `NotAvailable`; no 0183 field is mandatory, so a sentence
with every field empty is well formed. The producer rules:

- A number (`number` text, `UtcTime`, `UtcDate`): non-UTF-8, a parse
  failure or a range failure is `Invalid(Unparsable)`. Only NMEA numeric
  text is a number (an optional sign, digits, a decimal point); `nan`,
  `inf` and exponent spellings are `Invalid(Unparsable)`. 0183 numeric
  text has no wire integer, so no numeric invalid state carries a raw
  code.
- A one-byte letter code (`DataStatus`, `VtgMode`, `RmcNavStatus`,
  `TargetStatus`, `AngleReference`, `DistanceUnits`, `AcquisitionType`):
  an unnamed byte is `Invalid(Undefined(RawCode(byte)))`, two or more
  bytes `Invalid(Unparsable)`. Lowercase letters are accepted. The
  enums have no catch-all member.
- The GGA fix quality is a digit code: an undefined digit is
  `Invalid(Undefined(RawCode(digit)))`, the digit and not the ASCII
  byte. `NoFix` is a value the sender reported.
- A paired field (latitude with `N`/`S`, longitude with `E`/`W`, the
  HDG and RMC `E`/`W` magnitudes) takes one state: both halves empty is
  `NotAvailable`, exactly one empty is `Invalid(Unparsable)`, a letter
  outside the pair is `Invalid(Undefined(RawCode(byte)))`. The magnitude
  has no sign: the letter alone gives the direction, and a magnitude
  that starts with `+` or `-` is `Invalid(Unparsable)`. With a minus
  and a letter the text has two readings (`-3.1,W` is 3.1° west, or
  3.1° east with both applied); a plus has one, and the standard never
  writes it.
- A latitude or longitude is read only in the form of the standard: two
  digits of degrees (latitude) or three (longitude), two digits of
  minutes below 60, then an optional decimal point and a fraction of
  any number of digits, with no sign. Any other text, or a result
  beyond 90° or 180°, is `Invalid(Unparsable)`. Only the fixed width
  tells degrees and minutes from decimal degrees, so text with fewer or
  more digits is not read.
- A heading, a course or a bearing (HDT, HDG, RMC, VTG, TTM, the
  PRDID heading) is a value from 0 to 360, both ends included, and a
  deviation or a variation (the HDG and RMC `E`/`W` magnitudes) with a
  magnitude up to 180 (ADR-0032). A number outside the range is
  `Invalid(Unparsable)`: the standard gives the fields no range, the
  bound is the one of the quantity, and a number beyond it can be a
  mark for "no data". 360 stays 360. The rule reads the number, so
  `-0.0` is a value. The pitch and roll of PRDID and PSXN take no
  bound.
- A number with a defined field after it (the heading of HDT with `T`;
  the courses and speeds of VTG with `T`, `M`, `N` and `K`; the
  altitude and the geoid separation of GGA with `M`) is a value only
  beside that letter, in either case (ADR-0033). Beside another single
  byte it is `Invalid(Undefined(RawCode(byte)))`, and beside an empty
  field or one of two or more bytes `Invalid(Unparsable)`. An empty
  number is `NotAvailable` whatever stands beside it, so the two are
  not a paired field.
- TTM and TLL `name`: non-UTF-8 is `Invalid(Unparsable)`.
- TTM and TLL `reference_target` is `FieldState<bool>`: empty or absent
  is `Value(false)`, the standard's encoding of "not the reference
  target", never `NotAvailable`.

A status field (`DataStatus::Void`, a GGA quality of `NoFix`) qualifies
the sentence and changes nothing on the fields beside it. `AtLeast` and
`SenderError` are unreachable in 0183.

A field's value never fails the sentence. `decode` fails only for a
sentence with fewer fields than its decoder's floor; more fields than
the newest known version are ignored. `decode` on a known sentence type
with enough fields never returns `Err`, which the `nmea_0183_decode`
fuzz target asserts.

A floor follows traffic, as an AIS floor does (ADR-0034). It is the
shortest field count that an edition of the standard defines or that a
sender is seen to write in a sentence whose checksum verifies: RMC, VTG
and GLL take the sentence of an edition before 2.3, and GGA takes one
that ends before the ID of the differential reference station (see
`decode_gga`). The floors of TLL and TTM are older than the rule and
cite no evidence. A floor never parts a number from its defined field
and never splits a paired field. The fields are read by position, and
one past the end of the sentence is read as an empty field.

### Proprietary sentences

Both proprietary decoders are strict by default: the bytes alone do not
say how to read them, so the crate refuses to guess.

- **PSXN** (Kongsberg-family motion) carries six data fields whose
  meaning is install-configured. `DecodeOptions::psxn_layout` holds a
  `PsxnLayout` (default `rphx`: roll, pitch, heave, the rest ignored;
  parsed from the legacy layout string through `FromStr`). `PsxnData`
  has the same shape under every layout: `id`, `token` (opaque bytes)
  and `heave_m` take their data field's state; `roll_deg` and
  `pitch_deg` are derived, a direct angle winning over a sine-encoded
  one, and hold degrees under every layout: a direct data field is
  radians, or degrees when the layout's `angles_in_degrees` is set, and
  the angle of a sine-encoded data field is converted either way. They
  are `FieldState<f64>` too so the crate has one convention: a role no
  data field carries is `NotAvailable`, a sine argument outside ±1 or
  gimbal lock is `Invalid(Unparsable)`, and a sine-encoded roll whose
  pitch source is not a value takes the pitch's state.
- **PRDID** (motion, several vendors with incompatible field orders)
  decodes to `PrdidData::Raw` with the fields as bytes under the default
  `PrdidDialect::Unknown`; `DecodeOptions::with_prdid_dialect` selects
  `PitchRollHeading` or `RollPitchHeading`, each with its own typed
  struct and public decoder.

## marlin-ais

`#![no_std]` + `alloc` crate that decodes AIS messages carried in
`!AIVDM` / `!AIVDO` sentences. It sits on `marlin-nmea-envelope`, which
frames the sentence and checks the checksum as the checksum policy of
the source asks. The crate has no checksum policy of its own: the
caller sets it on the source the parser wraps (ADR-0023). It does not
depend on `marlin-nmea-0183`.

```text
bytes → marlin-nmea-envelope → RawSentence → parse_aivdm_wrapper
      → AisReassembler → armor::decode → decode_message → AisMessage
```

### Modules

- `aivdm` — `parse_aivdm_wrapper` reads the wrapper fields into
  `AivdmHeader`: fragment count and number, sequential id, channel,
  armored payload, fill bits, `is_own_ship` (`!AIVDO`), and the TAG
  block run that stood before the sentence.
- `armor` — the 6-bit ASCII armor codec (IEC 61162-1). `decode` turns
  payload characters into a packed bit buffer plus a bit count with the
  fill bits removed.
- `bit_reader` — `BitReader` reads unsigned, two's-complement signed,
  boolean, and 6-bit-ASCII string fields (ITU-R M.1371-6 §A7-3,
  Table 45). A read past the end returns zeros and never panics; a
  string stops at the end. `skip` moves the cursor with no read, and
  `position` reports it.
- `reassembly` — `AisReassembler` joins multi-sentence payloads and
  keeps the TAG block run of each fragment with its message:
  `ReassembledPayload::tag_blocks()` reads them as one run.
- `message` — `AisMessage { is_own_ship, repeat_indicator, body,
  corrections }`, the `AisMessageBody` enum, and the dispatcher:
  `decode_message` for a bit buffer, `decode` for a single-fragment
  `RawSentence`, and their `_with` forms that take `AisDecodeOptions`.
- `options` — `AisDecodeOptions` with its `ShortPayload` and
  `LongPayload` policies, and `AisCorrection`.
- `layout` — crate-private: the `floor..=ceiling` bit range of each
  typed message type, the policy check against it, and the stack buffer a
  padded payload is copied into.
- `parser` — `AisFragmentParser<P>` runs the whole pipeline over any
  envelope `SentenceSource` under one `AisDecodeOptions`. For a source
  mode chosen at runtime it wraps the envelope's `Parser` enum, which the crate re-exports; the
  crate has no mode enum of its own (ADR-0005). It has two pulls, and a
  parser is driven by one of them (ADR-0022). `next_message` reads
  sentences and yields an `AisMessage`. `next_tagged_message` reads
  lines from a `LineSource`, assembles the TAG block groups among them
  with a `TagBlockGroupAssembler` of its own, and yields a
  `TaggedAisMessage`: the message beside the TAG blocks of the lines
  that carried it, those of its whole group when its line is in one.
  It uses a group whole or not at all; the rustdoc of the pull has the
  rule and the errors it adds, for a line its group cannot take and for
  a group that is discarded.
- `shared_types` — `Dimensions`, `EpfdType`, `Timestamp`,
  `PositioningStatus`, `TransmitPower`, `is_auxiliary_craft_mmsi`, and
  the crate-private code-space partitions the decoders share: a `Partition<T>` table per
  numeric field (longitude, latitude, COG, heading, SOG, dimensions)
  and `coded` for the coded fields and the timestamp. The not-available
  and over-range codes are crate-private constants.
- `ship_type` — `ShipType`, `ShipCategory`, `HazardCategory` and
  `ShipSubtype`: the ship type of ITU-R M.1371-6 Table 51.
- `error` — `AisError` (`non_exhaustive`).
- One module per message layout, each with a public `decode_*` function
  and a minimum-bit-count constant:

| Module | Types | Struct | ITU-R M.1371-6 Annex 7 |
| --- | --- | --- | --- |
| `position_report_a` | 1, 2, 3 | `PositionReportA` | §A7-3.1, Table 46 |
| `static_voyage_a` | 5 | `StaticAndVoyageA` | §A7-3.3, Table 50 |
| `sar_aircraft_position_report` | 9 | `SarAircraftPositionReport` | §A7-3.7, Table 57 |
| `position_report_b` | 18 | `PositionReportB` | §A7-3.16, Table 68 |
| `extended_position_report_b` | 19 | `ExtendedPositionReportB` | §A7-3.17, Table 69 |
| `aid_to_navigation_report` | 21 | `AidToNavigationReport`, `AtonType` | §A7-3.19, Tables 71 and 72 |
| `static_data_b` | 24 | `StaticDataB24A`, `StaticDataB24B`, `ManufacturerId`, `VdesCapabilities` | §A7-3.22, Tables 76 to 78 |

Any other message type becomes `AisMessageBody::Other { msg_type,
raw_payload, total_bits, .. }`, so a caller can decode it with
`BitReader`.

### Field state

Every field the wire can put in a non-value state is a `FieldState<T>`
(ADR-0008). Each numeric field has one code-space partition, applied
in this order: the not-available code is `NotAvailable`; the
over-range code, where the field has one, is `AtLeast(bound)` with the
bound in engineering units (SOG 1022 → 102.2 kn, Type 9 SOG 1022 kn
and altitude 4094 m, dimensions 511 m and 63 m, draught 255 → 25.5 m);
a code inside the defined range is a `Value`; any other code inside
the field's width is `Invalid(Undefined(RawCode))` with the wire
integer as the raw code (latitude and longitude in 1/10 000 minute).
`SenderError` and `Invalid::Unparsable` are unreachable in AIS. A raw
code never appears outside the invalid state, and the wire codes are
not public: the state a field is in is on the field.

Enum fields follow the same rule: `NavStatus`, `ManoeuvreIndicator` and
`EpfdType` lost their not-available and reserved members, which are
the `NotAvailable` and invalid states on the field. An enum that has
`code()` carries the code of each variant as its discriminant, so a
numeric cast gives the code too (ADR-0031). Strings are
`FieldState<String>`, `NotAvailable` when all padding.

`ship_type` is `FieldState<ShipType>`, read against ITU-R M.1371-6
Table 51: 0 is not available, 1–99 is a value, and 100–255 is invalid.
A code the table reserves keeps the ship category of its group, so 87
is a tanker with no hazard category and no ship subtype stated: the one
coded field where a reserved code is a value
([ADR-0015](adr/0015-a-ship-type-keeps-its-category-under-a-reserved-code.md)).

### Edition

Every field is read against edition 6 of the recommendation, whatever
edition the station that sent the message was built to
([ADR-0021](adr/0021-marlin-ais-reads-every-station-against-one-edition.md)):
only Type 5 says which edition a station follows, in the AIS version
indicator, whose code 3 is `AisVersion::Itu1371v6`. Edition 6 took
two fields from bits that were spare: `transmit_power` on Types 1 to 3
and 18, and `vdes_capabilities` on Type 24 Part B. Both are plain
fields, and a station of an earlier edition reads as
`TransmitPower::High` and `VdesCapabilities::AisOnly`. It also gave
the Type 21 name extension a second use: one that starts with `@@@` is
the `label`, the text to show in place of the name, and is not joined
to the name. EPFD codes 9 and 12 to 14, which edition 5 left unused,
are values.

A status-carrying field is a `FieldState` of its own enum, so a status
is a value: timestamp 61–63 is `Timestamp::PositioningStatus` and rate
of turn ±127 ("turning at more than 5° per 30 s, no turn indicator")
is `RateOfTurn::NoIndicator`; only 60 and −128 are `NotAvailable`.

Plain fields keep their bare types: every one-bit flag, `mmsi`,
`radio_status`, `aton_status`, `AisVersion`, `AtonType`,
`AltitudeSensor`, `TransmitPower`, `VdesCapabilities` and
`Type24BExtent::MothershipMmsi`.

A field whose bits lie wholly or partly past `total_bits` is
`NotAvailable`: a decoder checks the bit range before trusting an
ADR-0007 saturated read, so a short payload never yields a fabricated
zero. Floors follow traffic seen in the wild: Type 5 accepts 420 and
422 bits, reading the destination at character granularity and `dte`
as `FieldState<bool>`; Types 9 and 19 keep `dte: bool` because their
floors cover the bit. Types 1/2/3 stay at 168 bits, the one departure
from gpsd, so `radio_status` never lies partly past the payload.

See [ADR-0008](adr/0008-decoded-fields-carry-a-field-state.md).

### Type 24 Part B vendor ID and manufacturer ID

The 42-bit field after the ship type identifies the unit, and the
editions define it two ways. Editions 2 and 3 make it seven characters
of text, the vendor ID. Edition 4 and later keep three characters, the
manufacturer's mnemonic code, and make the rest a unit model code and a
unit serial number. Stations of both kinds are on the air and the
message does not say which it comes from, so `StaticDataB24B` carries
`vendor_id` and `manufacturer_id`, both decoded every time, and the
crate does not judge between them. It is the one field read against
more than edition 6. See
[ADR-0025](adr/0025-the-vendor-id-of-type-24-part-b-is-read-both-ways.md).

### Payload length policy

Each typed message type has a layout of `floor..=ceiling` bits, in one
table in `layout.rs`; the per-type ranges and their sources are in
ADR-0035. The dispatcher, not the per-type decoders, compares the payload
with the layout, so every type applies the caller's `AisDecodeOptions` in
the same way:

- Below the floor: `ShortPayload::Reject` (the default) fails with
  `PayloadBelowFloor`. `ShortPayload::Pad { max_bits }` copies the
  payload into a zero-filled stack buffer of the floor length and decodes
  that, but never from fewer than the 38 identity bits (40 for Type 24).
- Above the ceiling: `LongPayload::Accept` (the default) decodes and
  ignores the trailing bits. `LongPayload::Reject` fails with
  `PayloadAboveCeiling`.

Both errors carry the message type, the bit count of the payload and the
floor or ceiling, so a caller can log or count a failure without a second
parse. `PayloadTooShort` is left for a payload with no message type to
name: fewer than the 8 bits of the type and the repeat
indicator, a fill-bits count larger than the payload, or a per-type `decode_*` function called
directly.

The outcome is on the message: `AisMessage::corrections` holds
`PaddedShort` or `IgnoredTrailing` under every policy, and is an empty
`Vec`, which does not allocate, when the payload fits. The per-type
`decode_*` functions keep their strict floor and ignore bits past their
layout. See
[ADR-0035](adr/0035-payload-length-policy-and-corrections.md).

### Type 24 Part B extent

The 30-bit field after the call sign holds ship dimensions, except on
an auxiliary craft (MMSI `98MIDxxxx`), where it holds the mother ship's
MMSI. `StaticDataB24B.extent` is a `Type24BExtent` enum chosen by
`is_auxiliary_craft_mmsi`. See
[ADR-0002](adr/0002-type24b-extent-by-mmsi-prefix.md).

Parts A and B are separate messages. The crate does not pair them; a
consumer pairs by MMSI.

### Reassembly

`AisReassembler` keys each open partial on `(channel, sequential_id)`
for every lookup, so the same sequential id can be open on channels A
and B at once. A single-fragment sentence returns immediately and
touches no state.

- Fragments must arrive in order. A fragment out of order, which
  includes a continuation with no partial on its key, yields
  `AisError::ReassemblyOutOfOrder` and discards the partial on its key,
  if one is open.
- A repeated fragment (2 again while 3 is expected) is out of order and
  discards the partial too. IEC 61162-1:2007 (7.3.8) has a listener
  discard the whole message on an error in any of its sentences, and the
  reassembler does not compare payloads, so it cannot tell a repeated
  fragment from a fragment of another message on the same key.
- One reassembler takes the sentences of one receiver. Each receiver
  assigns its own sequential ids, so a feed that interleaves the
  fragments of two receivers can put two messages on one key, and the
  reassembler can then complete a message from fragments of both. A feed
  that merges receivers and keeps each message's fragments together is
  as safe as one receiver; split any other by receiver first. The `s:`
  field of a fragment's TAG blocks is not part of the key: the later
  fragments of a message in a TAG block group usually carry none.
- A first fragment on a key that has a partial open replaces it.
- At most `DEFAULT_MAX_PARTIALS` (16) partials are open. One more
  evicts the oldest.
- Timeout is opt-in. `with_timeout_ms` sets the age limit. The crate
  never reads a clock, so the caller advances it with `tick(now_ms)`
  (also on `AisFragmentParser`); the reassembler keeps that
  time and stamps each fragment with it (ADR-0004). A partial opened
  before the first tick has no stamp and does not time out until a
  fragment joins it after a tick, which stamps it.
- The result of `feed_fragment` speaks for the fed fragment only. Every
  discarded partial queues one
  `AisError::ReassemblyDiscarded(DiscardedPartial)` with the cause
  (`Replaced`, `TimedOut`, `Evicted`, `OutOfOrder`) and the fragments the
  partial held, so fragments fed = completed + errored + discarded +
  held. See
  [ADR-0011](adr/0011-discarded-partials-are-queued-records.md).

### Python binding class policy

`marlin.ais` exposes one binding class per message struct (Types 1, 2,
and 3 share `PositionReportA`) plus a `type_tag` string on `AisMessage`
that names the variant. Coded enums (`NavStatus`, `EpfdType`, `AtonType`,
`PositioningStatus`) are int-backed binding classes, and the dataclass
mirrors in `marlin.dataclasses` store them as `int`. `ShipType` is a
value type that converts to its Table 51 code with `int()`, and a mirror
stores that code; its `ShipCategory`, `HazardCategory` and `ShipSubtype`
are int-backed too and are read from the `ShipType`, never from a
mirror.

A field state is `marlin.field.FieldState`, a frozen class with five
nested variant classes (`FieldState.Value(value)`,
`FieldState.AtLeast(bound)`, `FieldState.NotAvailable()`,
`FieldState.SenderError(code)`, `FieldState.Invalid(code)`) matched by
`isinstance` or `match`. The base class carries `kind` (the Rust
`Kind::name()` string, so both languages share one table), `value` and
`value_or_bound`. It has no `__bool__`: every state is truthy.

A Rust enum that carries data in a field position is a sum type of the
same shape, one variant class per Rust variant nested under the type's
class:

| Rust field | Python property |
| --- | --- |
| `rate_of_turn: FieldState<RateOfTurn>` | `rate_of_turn: FieldState[RateOfTurn]`, `RateOfTurn.DegPerMin` / `RateOfTurn.NoIndicator` |
| `timestamp: FieldState<Timestamp>` | `timestamp: FieldState[Timestamp]`, `Timestamp.Second` / `Timestamp.PositioningStatus` |
| `extent: Type24BExtent` | `extent: Type24BExtent`, `Type24BExtent.Dimensions` / `Type24BExtent.MothershipMmsi` |

`marlin.envelope.Grouped`, what `TagBlockGroupAssembler.feed` answers,
has the same shape (`Grouped.NotGrouped()`, `Grouped.Held()`,
`Grouped.Complete(group)`) though it stands in no field. It and the
other classes of the assembler (`Grouping`, `TagBlockGroup`,
`DiscardedGroup`) are working objects with no dataclass mirror.
`marlin.ais.TaggedAisMessage`, what the tagged pull of `AisParser`
yields, has none either: its `message` and its `tag_blocks` each
convert. `marlin.ais.DiscardedPartial`, the discard record of a
`PartialDiscardedError`, is a working object too and has none.

The decode options and their report follow the same rule outside a field
position: `ShortPayload.Reject` / `ShortPayload.Pad` and
`AisCorrection.PaddedShort` / `AisCorrection.IgnoredTrailing` are variant
classes, `AisMessage.corrections` is a tuple of them, and `LongPayload`,
which carries no data, is an int-backed enum.

A binding class compares and hashes by what it holds: the classes of a
message, the value types, the enums, the sum types, the classes of
`marlin.envelope`, `PsxnLayout` and `DecodeOptions`. `St0601` has
setters, so it compares and has no hash. A parser, `BitReader` and
`TagBlockGroupAssembler` compare by identity. A binding object is
never equal to its dataclass mirror. See
[ADR-0026](adr/0026-a-binding-class-compares-and-hashes-by-what-it-holds.md).

A field-state property returns `FieldState[T]` only. Constructors and
`St0601` setters accept `FieldState[T] | T | None`, coercing a bare
value to `Value` and `None` to `NotAvailable()`; the stubs type the two
sides asymmetrically.
A constructor checks the kind of each argument and never a number
against the range of its wire field: `AisMessage` raises for a body
that is no instance of a body class and for a type tag that the class
of the body does not take, and it takes a repeat indicator of 200. See
[ADR-0028](adr/0028-a-python-constructor-checks-the-kind-of-an-argument-not-the-range-of-its-wire-field.md).
The constructor of the binding class of a message takes its arguments
by keyword only, and its dataclass mirror is `kw_only`, so a field
added later moves no argument; a value type, `ShipType`, `BitReader`
and a variant class take theirs in position. See
[ADR-0030](adr/0030-a-binding-class-that-can-grow-takes-its-fields-by-keyword.md).
The mirrors carry a field as one of five generic frozen dataclasses
with a `kind` literal, and a sum type's variants as dataclasses nested
under a namespace class of the type's name; `to_dataclass` finds a
mirror by the binding class's qualified name.
See
[ADR-0009](adr/0009-python-bindings-carry-sum-types-as-variant-classes.md).
