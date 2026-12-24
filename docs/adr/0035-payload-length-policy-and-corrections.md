# The payload length is a caller policy, and each message reports its corrections

Until this decision each typed AIS decoder rejected a payload below its
floor with `PayloadTooShort` and ignored every bit past its layout with no
signal. The decoder was strict at one end and lenient at the other, and
the caller could not choose either policy or see what the decoder did. A
comparison with libais on 50 million production messages showed both
costs. Type 18 payloads of 162 bits, one armor character short of 168,
failed, although the positions in them are real; libais and ais-tools pad
and decode them (about 4 messages per million). Type 5 payloads of the
wrong length and "Type 27" payloads of 168 bits decoded with the trailing
bits ignored, and some of them gave garbage values (about 2.5 per
million).

Each typed message type now has a layout of `floor..=ceiling` bits, kept
in one table in `crates/marlin-ais/src/layout.rs`. `AisDecodeOptions`
carries two policies, and `decode_message_with` applies them to every
typed message type in one place:

- `ShortPayload::Reject` (the default) fails a payload below the floor.
  `ShortPayload::Pad { max_bits }` copies a payload that is at most
  `max_bits` short into a zero-filled stack buffer of the floor length and
  decodes that. Padding never starts below the 38 bits of message type,
  repeat indicator and MMSI, or the 40 bits of a Type 24, whose part number
  selects the layout.
- `LongPayload::Accept` (the default) decodes a payload above the ceiling
  and ignores the trailing bits. `LongPayload::Reject` fails it with
  `AisError::PayloadAboveCeiling { msg_type, ceiling_bits, total_bits }`.

Every `AisMessage` carries `corrections: Vec<AisCorrection>`, filled under
every policy: `PaddedShort { floor_bits, total_bits }` or
`IgnoredTrailing { ceiling_bits, total_bits }`. A long payload that the
default accepts is now visible, so a caller can count or drop it without
a second policy. The `Vec` is empty in the common case, and an empty
`Vec` does not allocate. `AisMessageBody::Other` has no layout and no
correction.

The defaults are the old behaviour, so every existing call site decodes
the same messages and fails the same ones, with the errors below. `decode_message`, `decode` and the `AisFragmentParser`
constructors use the default; `decode_message_with`, `decode_with`,
`AisFragmentParser::with_options` and `set_options` take a choice. The
per-type `decode_*` functions keep their strict floor: they are the
bit-level primitives, and the policy lives in the dispatcher so that no
type can apply it differently.

## Errors

A payload that the policy fails names its message type and both lengths,
because the dispatcher knows all three when it fails the payload:

- `AisError::PayloadBelowFloor { msg_type, floor_bits, total_bits }`, for
  example "Type 18 payload has 162 bits, below the 168-bit floor". A
  Type 24 names the floor of the part it reached: Part A's 160 bits before
  the part number is read, and the part's own floor after.
- `AisError::PayloadAboveCeiling { msg_type, ceiling_bits, total_bits }`,
  for example "Type 27 payload has 168 bits, above the 96-bit ceiling".

The length fields of both errors are `u16`, so that `AisError` stays at
16 bytes or fewer (a test holds it there). `total_bits` saturates at `u16::MAX`; a
floor or a ceiling is never above 424.

A consumer that logs failures at production volume could see only
"payload too short for the chosen decoder", and had to parse the sentence
again to learn which type failed and by how much. `PayloadTooShort` stays,
for a payload with no message type to name: fewer than the 8 bits of the
type and the repeat indicator, a fill-bits count larger than the armored payload, or a per-type
`decode_*` function called directly. Those functions keep their behaviour,
because a caller that calls one already knows the type.

The Python `AisError` carries the same data as attributes: `variant`, a
snake-case name for every `AisError` variant (as `KlvError.variant` does
for `KlvDecodeError`), and `msg_type`, `total_bits`, `floor_bits` and
`ceiling_bits`. Every attribute is on every `AisError`, `None` where it
does not apply, so a handler reads them without a default.

## Layouts

| Type | Floor | Ceiling | Source |
| --- | --- | --- | --- |
| 1, 2, 3 | 168 | 168 | Table 46 |
| 4, 11 | 168 | 168 | Table 49 |
| 5 | 420 | 424 | Table 50 ends at 424 with the DTE bit and a spare bit. The floor of 420 is the existing one: 420- and 422-bit payloads are common in the wild and decode with `dte` not available. |
| 9 | 168 | 168 | Table 57 |
| 18 | 168 | 168 | Table 68 |
| 19 | 312 | 312 | Table 69 |
| 21 | 272 | 360 | Table 71: the fixed part, a name extension of at most 14 characters (84 bits) and 4 spare bits to the byte boundary. libais accepts the same range. |
| 24 Part A | 160 | 168 | Table 76 gives 160. Transmitters also send the one-slot length of 168, and libais accepts both, so 168 is not reported as trailing bits. |
| 24 Part B | 168 | 168 | Table 77 |
| 27 | 96 | 96 | Table 83 |

The table numbers are those of ITU-R M.1371-6 (ADR-0021). A floor here
is the one the decoder already had; ADR-0034 gives the rule by which a
floor follows the traffic seen, and lowering one is a change to this
table that needs no policy from the caller.

A padded payload decodes as one of the floor length. A field that lies in
the appended bits decodes from zeros, as an ADR-0007 past-end read does.
With a 6-bit pad the appended bits fall in:

- `radio_status` on Types 1/2/3, 4, 9, 11 and 18;
- plain flags and the AtoN status on Types 19 and 21;
- `epfd` on Type 24 Part B, whose zero code is not available;
- the last text character on Type 5 (`destination`) and Type 24 Part A
  (`vessel_name`), which can decode partly from zeros;
- the low bits of `course_over_ground_deg` and the position latency flag on
  Type 27.

A larger `max_bits` reaches more field-state fields. The `PaddedShort`
correction gives the count of appended bits, so a caller can tell which
fields came from the wire.

## Considered options

- Pad and accept silently, as libais and ais-tools do: no caller could
  tell a padded position from a received one.
- A `bool` per policy (`pad_short`, `reject_long`): no room for the pad
  limit, and a third policy would need a second flag.
- Per-type options (a pad limit for Type 18 only): the observed defects are
  one armor character on any type, and a per-type table would be a second
  layout table for callers to keep in step.
- Report corrections only when a non-default policy is chosen: a long
  payload accepted by default would stay invisible, the defect that
  started this decision.
- `Option<AisCorrection>` instead of a `Vec`: the two corrections cannot
  occur together today, but a future correction (a Type 24 part code that
  contradicts the payload length, as libais repairs) could occur with one.
  An empty `Vec` costs no allocation.
- Keep `PayloadTooShort` for every short payload and add the type and the
  lengths to it: the variant would carry a message type it does not have
  when it comes from the armor or from fewer than 8 bits, and an `Option`
  for that case would make every caller handle a `None` the dispatcher
  never gives.
- A new error type for the length policy beside `AisError`: every entry
  point already returns `AisError`, and a second type would need a
  conversion at each one.
- Mark the field states in the padded bits not available: more exact, but
  it needs a bit-range check on every field of every decoder. The
  correction already names the padded span; the follow-up is in TODO.md.
