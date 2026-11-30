// Panic-freedom probe: every public entry point must return Err / None / bounded
// output (never panic) on hostile untrusted inputs.
use diffloom_core::{
    bitap_match, diff_from_delta, match_main, patch_apply, patch_from_text, DiffEngine,
    DiffOptions, DiffRequest, MatchOptions, MatchRequest, PatchApplyRequest, PatchOptions,
};

#[test]
fn public_apis_never_panic_on_hostile_input() {
    let owned_big = "a".repeat(10_000);
    let hostile = [
        "",
        "\u{0}",
        "@@",
        "@@ -x +y @@\n",
        "@@ -1,999999999999999999999 +1,1 @@\n x\n",
        "@@ -18446744073709551615,1 +1,1 @@\n x\n",
        "@@ -0,5 +1,5 @@\n abcde\n",
        "@@ -1,1 +1,1 @@\n?q\n",
        "@@ -1,1 +1,1 @@\n😀\n",
        "@@ -1,1 +1,1 @@\né\n",
        "@@ -1,1 +1,1 @@\n %FF\n",
        "@@ -1,1 +1,1 @@\n %2\n",
        "@@ -1,1 +1,1 @@\n a\n",
        "😀1\t=999999999999999999999",
        "\u{ffff}\u{10ffff}",
        owned_big.as_str(),
    ];

    for bad in hostile {
        let _ = patch_from_text(bad);
        let _ = diff_from_delta(bad, bad);
        let _ = match_main(bad, bad, usize::MAX, MatchOptions::default());
        let _ = bitap_match(bad, bad, usize::MAX, MatchOptions::default());
        let _ = patch_apply(&[], bad, MatchOptions::default());
        let _ = DiffEngine::new(DiffOptions {
            max_work: 8,
            max_diffs: 2,
            max_input_units: 4,
            ..DiffOptions::default()
        })
        .diff_with_status(bad, bad);
        let _ = DiffRequest {
            old: bad,
            new: bad,
            options: DiffOptions {
                max_work: 16,
                ..DiffOptions::default()
            },
            cancel: None,
        }
        .execute();
        let _ = MatchRequest {
            text: bad,
            pattern: bad,
            location: usize::MAX,
            options: MatchOptions::default(),
            cancel: None,
        }
        .execute();
        let _ = PatchApplyRequest {
            patches: Vec::new(),
            text: bad,
            options: MatchOptions::default(),
            patch_options: PatchOptions::default(),
            cancel: None,
        }
        .execute();
    }
}
