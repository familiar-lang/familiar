//! The fuzz target for `fam::fuzz::source`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fam::fuzz::source(data));
