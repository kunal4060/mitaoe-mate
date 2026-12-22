#![no_main]

use std::hint::black_box;

use libfuzzer_sys::fuzz_target;
use page_proof::http;

fuzz_target!(|data: &[u8]| {
    let _ = black_box(http::frame(data));
});
