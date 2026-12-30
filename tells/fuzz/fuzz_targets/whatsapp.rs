#![no_main]
// WhatsApp chat text: line grammar, date-order inference, pattern table, streaming lines.
mod common;
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    common::parse("WhatsApp Chat with Fuzz.txt", data);
});
