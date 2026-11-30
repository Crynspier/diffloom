#![no_main]

use diffloom_core::{patch_apply, patch_from_text, MatchOptions};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };
    let mut parts = input.splitn(4, '\0');
    let patch = parts.next().unwrap_or_default();
    let text = parts.next().unwrap_or_default();
    let threshold = parts.next().unwrap_or_default().len() % 100;
    let distance = parts.next().unwrap_or_default().len() % 64;
    // FFI boundary: exercise owned-string and error paths the C ABI uses.
    let options = MatchOptions {
        threshold: f64::from(threshold as u8) / 100.0,
        distance,
        ..MatchOptions::default()
    };
    if let Ok(parsed) = patch_from_text(patch) {
        let _ = patch_apply(&parsed, text, options);
        // Opaque-handle equivalent: diff length only, no string formatting.
        let _ = diffloom_core::DiffEngine::new(diffloom_core::DiffOptions::default())
            .diff(patch, text)
            .len();
    }
});

