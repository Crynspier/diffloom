use diffloom_core::{
    bitap_match, diff_from_delta, diff_text1, diff_text2, diff_to_delta, patch_apply,
    patch_from_text, patch_make, patch_to_text, CleanupMode, DiffEngine, DiffMode, DiffOptions,
    MatchOptions,
};

#[test]
fn property_diff_cleanup_patch_and_chains() {
    let mut seed: u64 = 0x1234_5678_9abc_def1;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let alpha = ['a', 'b', 'c', ' ', '\n', 'x', 'ą', '😀'];

    for iter in 0..800 {
        let la = (next() % 32) as usize;
        let lb = (next() % 32) as usize;
        let lc = (next() % 32) as usize;
        let a: String = (0..la)
            .map(|_| alpha[(next() as usize) % alpha.len()])
            .collect();
        let b: String = (0..lb)
            .map(|_| alpha[(next() as usize) % alpha.len()])
            .collect();
        let c: String = (0..lc)
            .map(|_| alpha[(next() as usize) % alpha.len()])
            .collect();

        // 1. Reconstruction + delta roundtrip across modes & cleanups.
        let mode = match iter % 3 {
            0 => DiffMode::Native,
            1 => DiffMode::DmpCompatible,
            _ => DiffMode::Exact,
        };
        let cleanup = match iter % 5 {
            0 => CleanupMode::None,
            1 => CleanupMode::Merge,
            2 => CleanupMode::Semantic,
            3 => CleanupMode::SemanticLossless,
            _ => CleanupMode::Efficiency,
        };
        let opts = DiffOptions {
            mode,
            cleanup,
            ..DiffOptions::default()
        };
        let diffs = DiffEngine::new(opts).diff(&a, &b);
        assert_eq!(diff_text1(&diffs), a);
        assert_eq!(diff_text2(&diffs), b);

        let delta = diff_to_delta(&diffs);
        let from_delta = diff_from_delta(&a, &delta).unwrap();
        assert_eq!(diff_text2(&from_delta), b);

        // 2. Patch chain invariant (§24): apply(patch2, apply(patch1, A)) == C.
        let p1 = patch_make(&a, &b, DiffOptions::default());
        let p2 = patch_make(&b, &c, DiffOptions::default());
        let p1_parsed = patch_from_text(&patch_to_text(&p1)).unwrap();
        let p2_parsed = patch_from_text(&patch_to_text(&p2)).unwrap();
        let mid = patch_apply(&p1_parsed, &a, MatchOptions::default()).unwrap();
        assert_eq!(mid.text, b);
        let end = patch_apply(&p2_parsed, &mid.text, MatchOptions::default()).unwrap();
        assert_eq!(end.text, c);
    }

    // 3. Bitap must never return a match for disjoint alphabets.
    let disjoint_text = "zzzzzzzzzzzzzzzzzzzz";
    for pat in ["abc", "defgh", "1234567", "😀😎🚀"] {
        assert_eq!(
            bitap_match(disjoint_text, pat, 0, MatchOptions::default()),
            None,
            "false positive on {pat:?}"
        );
    }
}
