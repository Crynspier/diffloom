#![no_main]

use diffloom_core::{bitap_match, MatchOptions};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };
    let mut parts = input.splitn(3, '\0');
    let text = parts.next().unwrap_or_default();
    let pattern = parts.next().unwrap_or_default();
    let loc = parts.next().unwrap_or_default().len() % 16;
    let _ = bitap_match(text, pattern, loc, MatchOptions::default());
});
