//! Runs raw bytes, as one source, through the decoding, parsing and rendering `fam check` does.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fam::fuzz::source(data));
