//! Fuzz target for the tagged pull of the AIS parser.
//!
//! Builds lines from the input, feeds them to an
//! `AisFragmentParser<Streaming>` with ticks between them, and drains
//! `next_tagged_message` after every step: the envelope, the TAG block
//! group assembler, the reassembler and the decode in one harness.
//!
//! Contract: **no panic**, which holds the reader of a tagged message
//! to its claim that the TAG block runs it keeps always read back as
//! one run: a debug assertion there fails the run otherwise.
//!
//! Also held: the group assembler and the reassembler never exceed
//! their limits, and a message comes with at least one TAG block,
//! since every line the harness builds has one.
//!
//! Input: four bytes per step. A first byte with the top bit set is a
//! tick; any other is a line: a TAG block with or without a `g:` field,
//! then a single-fragment message, a fragment of a message of two or
//! three, a sentence that is not AIS, or nothing (a lone TAG block
//! run). Line
//! numbers and totals are in `0..=4` and group codes in `0..=2`, with a
//! limit of three lines and two open groups, so that complete groups,
//! unreadable fields and every cause of a discard all occur.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run ais_tagged_parser
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_ais::{AisFragmentParser, AisReassembler, Streaming, TagBlockGroupAssembler};

const MAX_PARTIALS: usize = 2;
const MAX_OPEN_GROUPS: usize = 2;
const MAX_LINES: u32 = 3;

/// A Type 1 position report in one fragment.
const SINGLE: &str = "13aGmP0P00PD;88MD5MTDww@2<0L";
/// The two fragments of a Type 5 report, from the multi-fragment
/// example of gpsd `www/AIVDM.adoc` (BSD-2-Clause); a message of three
/// repeats the second.
const FIRST_OF_SEVERAL: &str = "55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53";
const LATER_OF_SEVERAL: &str = "1@0000000000000";

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |acc, &b| acc ^ b)
}

fn sentence(start: char, body: &str) -> String {
    format!("{start}{body}*{:02X}", checksum(body.as_bytes()))
}

/// One line with its line end: a TAG block, then a sentence unless the
/// line is a lone run.
fn line(op: u8, a: u8, b: u8, c: u8) -> Vec<u8> {
    let content = match op % 4 {
        0 => "s:r1,c:1577836800".to_owned(),
        1 => format!("g:{}-{}", a % 5, b % 5),
        2 => format!("s:r1,g:{}-{}-{}", a % 5, b % 5, c % 3),
        _ => format!("g:{}-{}-{}", a % 5, b % 5, c % 3),
    };
    let mut out = format!("\\{content}*{:02X}\\", checksum(content.as_bytes()));

    let channel = if op & 0x04 == 0 { 'A' } else { 'B' };
    let sequential_id = c % 2;
    match (op >> 3) % 8 {
        0 | 1 => out.push_str(&sentence('!', &format!("AIVDM,1,1,,{channel},{SINGLE},0"))),
        2 => out.push_str(&sentence(
            '!',
            &format!("AIVDM,2,1,{sequential_id},{channel},{FIRST_OF_SEVERAL},0"),
        )),
        3 => out.push_str(&sentence(
            '!',
            &format!("AIVDM,2,2,{sequential_id},{channel},{LATER_OF_SEVERAL},2"),
        )),
        4 => out.push_str(&sentence(
            '!',
            &format!("AIVDM,3,1,{sequential_id},{channel},{FIRST_OF_SEVERAL},0"),
        )),
        5 => out.push_str(&sentence(
            '!',
            &format!(
                "AIVDM,3,{},{sequential_id},{channel},{LATER_OF_SEVERAL},2",
                2 + a % 2
            ),
        )),
        6 => out.push_str(&sentence('$', "SAVSI,r1,3")),
        _ => {}
    }
    out.push_str("\r\n");
    out.into_bytes()
}

fn drain(parser: &mut AisFragmentParser<Streaming>) {
    while let Some(result) = parser.next_tagged_message() {
        if let Ok(tagged) = result {
            assert!(
                !tagged.tag_blocks().is_empty(),
                "every line fed had a TAG block"
            );
        }
    }
    assert!(parser.reassembler().held_partials() <= MAX_PARTIALS);
    assert!(parser.group_assembler().open_groups() <= MAX_OPEN_GROUPS);
    assert!(parser.group_assembler().held_lines() <= MAX_OPEN_GROUPS * MAX_LINES as usize);
}

fuzz_target!(|data: &[u8]| {
    // Few slots, short groups and a short age limit on both, so every
    // cause of a discard happens within a short input.
    let mut parser = AisFragmentParser::with_group_assembler(
        Streaming::new(),
        AisReassembler::with_timeout_ms(MAX_PARTIALS, 1_000),
        TagBlockGroupAssembler::with_timeout_ms(MAX_OPEN_GROUPS, MAX_LINES, 1_000),
    );

    for &[op, a, b, c] in data.as_chunks::<4>().0 {
        if op & 0x80 != 0 {
            // Any clock, backwards included.
            parser.tick(u64::from(u16::from_be_bytes([a, b])) * 16);
        } else {
            parser.feed(&line(op, a, b, c));
        }
        drain(&mut parser);
    }
});
