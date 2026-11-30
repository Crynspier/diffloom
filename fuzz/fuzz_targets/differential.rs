#![no_main]

use diffloom_core::{
    bitap_match, diff_text1, diff_text2, match_main, patch_apply, patch_from_text, patch_make,
    patch_to_text, DiffEngine, DiffMode, DiffOptions, MatchOptions,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };
    let mut parts = input.splitn(2, '\0');
    let old = parts.next().unwrap_or_default();
    let new = parts.next().unwrap_or_default();

    // 1. Diff reconstruction invariant across all modes.
    for mode in [DiffMode::Native, DiffMode::DmpCompatible, DiffMode::Exact] {
        let opts = DiffOptions {
            mode,
            max_work: 200_000,
            ..DiffOptions::default()
        };
        let diffs = DiffEngine::new(opts).diff(old, new);
        assert_eq!(diff_text1(&diffs), old);
        assert_eq!(diff_text2(&diffs), new);
    }

    // 2. Differential match invariant: bitap_match and match_main must agree
    //    for short patterns (<= max_bits).
    let mopts = MatchOptions {
        max_work: 200_000,
        ..MatchOptions::default()
    };
    if old.chars().count() <= mopts.max_bits {
        assert_eq!(
            bitap_match(new, old, 0, mopts),
            match_main(new, old, 0, mopts)
        );
    }

    // 3. Patch make -> serialize -> parse -> apply exact roundtrip.
    let patches = patch_make(old, new, DiffOptions::default());
    let serialized = patch_to_text(&patches);
    let parsed = patch_from_text(&serialized).expect("generated patch must parse");
    let applied = patch_apply(&parsed, old, MatchOptions::default()).expect("apply must succeed");
    assert_eq!(applied.text, new);
});
