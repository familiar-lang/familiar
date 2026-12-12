//! The fuzz target for `fam::fuzz::format`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fam::fuzz::format(data));
