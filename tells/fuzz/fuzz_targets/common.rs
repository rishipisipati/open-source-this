// Shared by the three targets: parse one input with small caps; must never panic.
use tells_core::config::Thresholds;
use tells_core::parse::{InputFile, ParseOptions, parse_file};
use tells_core::time::TzTable;
use tells_core::view::Choices;

pub fn parse(name: &str, bytes: &[u8]) {
    let t = Thresholds {
        max_json_entry_bytes: 4 << 20,
        max_text_entry_bytes: 4 << 20,
        max_zip_entries: 10_000,
        ..Thresholds::default()
    };
    let tz = TzTable::eu_rule("Europe/Lisbon", 0, 2018, 2027);
    let choices = Choices::default();
    let opts = ParseOptions { tz: &tz, thresholds: &t, choices: &choices, owner_hint: None };
    let mut src = bytes.to_vec();
    let mut input = InputFile { file_id: "fuzz", name, sample: false, src: &mut src };
    let _ = parse_file(&mut input, &opts, &mut |_| {});
}
