//! The fuzz target for `fam::fuzz::check`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fam::fuzz::check(data));
