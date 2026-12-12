//! Checks the formatter's properties on a source in the one format with the gaps the bytes pick.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fam::fuzz::format(data));
