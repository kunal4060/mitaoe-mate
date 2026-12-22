#![no_main]

use std::hint::black_box;

use libfuzzer_sys::fuzz_target;
use page_proof::content::{Content, binding};
use page_proof::pattern;

fuzz_target!(|data: &[u8]| {
    // The challenge/device are constants, so a statement that fails to
    // build is a broken fixture: fail loudly instead of fuzzing nothing.
    let stmt = Content::new(binding(
        "00112233445566778899aabbccddeeff",
        "0123456789abcdef0123456789abcdef",
    ))
    .statement()
    .expect("constant content statement builds");
    let _ = black_box(pattern::match_plain(data, &stmt.request));
    let _ = black_box(pattern::match_plain(data, &stmt.page));
});
