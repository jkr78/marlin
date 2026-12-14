//! Fuzz target for the TAG block group assembler's line accounting.
//!
//! Builds lines from the input, feeds them through `Streaming`, and
//! feeds every line it yields to a `TagBlockGroupAssembler`, with ticks
//! between them. The count is checked after every step.
//!
//! Contract: **every line fed is accounted for.** It is answered as not
//! grouped, it ends in a complete group, in an `Err` for that line, in
//! the lines of a discard record, or in an open group still held:
//! fed = not grouped + completed + errored + discarded + held.
//!
//! Also held: the assembler never exceeds its two limits, and takes no
//! line of a group whose total is above the line limit; a feed
//! discards at most one group; a complete group and a discard record
//! give back the lines they count, in line order and on one group code,
//! and a complete group has as many lines as its total.
//!
//! Input: four bytes per step. A first byte with the top bit set is a
//! tick; any other is a line. Line numbers and totals are in `0..=5`
//! and group codes in `0..=3`, with a limit of three lines and two open
//! groups, so that unreadable fields, replacements, evictions, lines out
//! of order, totals above the limit and completions all occur.
//!
//! Run:
//! ```sh
//! cargo +nightly fuzz run tag_block_groups
//! ```

#![no_main]

use libfuzzer_sys::fuzz_target;
use marlin_nmea_envelope::{Grouped, Line, SentenceSource, Streaming, TagBlockGroupAssembler};

const MAX_OPEN_GROUPS: usize = 2;
const MAX_LINES: u32 = 3;

#[derive(Default)]
struct Tally {
    fed: usize,
    not_grouped: usize,
    completed: usize,
    errored: usize,
    discarded: usize,
}

impl Tally {
    fn feed(&mut self, assembler: &mut TagBlockGroupAssembler, line: &Line<'_>) {
        self.fed += 1;
        // A line whose total is above the limit is never taken, as a
        // first line or as a later one.
        let above_the_limit = matches!(
            line.tag_blocks().grouping(),
            Ok(Some(grouping)) if grouping.total > MAX_LINES
        );
        let answer = assembler.feed(line);
        assert!(
            !above_the_limit || answer.is_err(),
            "a line of a group above the line limit was taken"
        );
        match answer {
            Ok(Grouped::NotGrouped) => self.not_grouped += 1,
            Ok(Grouped::Held) => {}
            Ok(Grouped::Complete(group)) => {
                let total = check_lines(group.lines(), group.len(), group.code());
                assert_eq!(total, Some(group.len()), "a complete group has its total");
                assert!(group.len() <= MAX_LINES as usize);
                self.completed += group.len();
            }
            Err(_) => self.errored += 1,
        }
        assert!(
            self.drain(assembler) <= 1,
            "a feed discards at most one group"
        );
    }

    /// Take every discard record and check the count. Returns how many
    /// records there were.
    fn drain(&mut self, assembler: &mut TagBlockGroupAssembler) -> usize {
        let mut records = 0;
        while let Some(record) = assembler.take_discard() {
            records += 1;
            assert!(!record.is_empty());
            check_lines(record.lines(), record.len(), record.code());
            self.discarded += record.len();
        }
        assert!(assembler.open_groups() <= MAX_OPEN_GROUPS);
        assert!(assembler.held_lines() <= MAX_OPEN_GROUPS * MAX_LINES as usize);
        assert_eq!(
            self.fed,
            self.not_grouped
                + self.completed
                + self.errored
                + self.discarded
                + assembler.held_lines()
        );
        records
    }
}

/// Check that `lines` are `len` lines numbered from 1 on group code
/// `code`. Returns the total they give.
fn check_lines<'a>(lines: impl Iterator<Item = Line<'a>>, len: usize, code: u32) -> Option<usize> {
    let mut count = 0;
    let mut total = None;
    for line in lines {
        count += 1;
        let grouping = line
            .tag_blocks()
            .grouping()
            .expect("a held line has a `g:` that reads")
            .expect("a held line has a `g:`");
        assert_eq!(grouping.code, code);
        assert_eq!(grouping.line as usize, count);
        assert_eq!(*total.get_or_insert(grouping.total), grouping.total);
    }
    assert_eq!(count, len, "every held line reads back");
    total.map(|total| total as usize)
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |acc, &b| acc ^ b)
}

/// One line with its line end: a TAG block, then a sentence unless the
/// line is a lone run.
fn line(op: u8, a: u8, b: u8, c: u8) -> Vec<u8> {
    let code = if op & 0x10 == 0 {
        format!("{}", c % 4)
    } else {
        format!("{:03}", c % 4)
    };
    let content = match op % 8 {
        0 => String::new(),
        1 => "c:1577836800".to_owned(),
        2 => format!("g:{}-{}", a % 6, b % 6),
        3 => format!("s:r1,g:{}-{}-{code},n:{c}", a % 6, b % 6),
        _ => format!("g:{}-{}-{code}", a % 6, b % 6),
    };
    let mut out = Vec::new();
    if !content.is_empty() {
        // A mismatched checksum rejects nothing.
        let declared = checksum(content.as_bytes()) ^ u8::from(op & 0x20 != 0);
        out.extend_from_slice(format!("\\{content}*{declared:02X}\\").as_bytes());
    }
    if content.is_empty() || op & 0x40 == 0 {
        let body = format!("GPGGA,{a},{b}");
        out.extend_from_slice(format!("${body}*{:02X}", checksum(body.as_bytes())).as_bytes());
    }
    out.extend_from_slice(b"\r\n");
    out
}

fuzz_target!(|data: &[u8]| {
    let mut source = Streaming::new();
    // Few slots, short groups and a short age limit, so every cause of
    // a discard happens within a short input.
    let mut assembler = TagBlockGroupAssembler::with_timeout_ms(MAX_OPEN_GROUPS, MAX_LINES, 1_000);
    let mut tally = Tally::default();

    for &[op, a, b, c] in data.as_chunks::<4>().0 {
        if op & 0x80 != 0 {
            // Any clock, backwards included.
            assembler.tick(u64::from(u16::from_be_bytes([a, b])) * 16);
            tally.drain(&mut assembler);
            continue;
        }
        source.feed(&line(op, a, b, c));
        let mut yielded = 0;
        while let Some(answer) = source.next_line() {
            let fed_line = answer.expect("the harness builds well-formed lines");
            yielded += 1;
            tally.feed(&mut assembler, &fed_line);
        }
        assert_eq!(yielded, 1, "one line was fed to the source");
    }
});
