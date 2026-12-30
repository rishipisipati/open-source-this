#![no_main]
// Whole archives: central directory, ZIP64, inflate caps, detection, every JSON parser.
mod common;
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    common::parse("facebook-fuzz.zip", data);
    let mut src = data.to_vec();
    if let Ok(entries) = tells_core::zipread::list(&mut src, 1_000) {
        for e in entries.iter().take(16) {
            let _ = tells_core::zipread::read_entry(&mut src, e, 4 << 20);
        }
    }
});
