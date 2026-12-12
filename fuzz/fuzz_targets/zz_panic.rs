//! Panics at once, to show the fuzz job runs every target.
#![no_main]

libfuzzer_sys::fuzz_target!(|_data: &[u8]| panic!("zz_panic"));
