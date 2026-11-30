use diffloom_core::{
    diff_text1, diff_text2, patch_apply, patch_make, DiffEngine, DiffOptions, MatchOptions,
    ResourcePolicy, WorkLimitReason,
};

#[test]
fn stress_large_and_pathological_inputs_are_bounded() {
    // 1. 50 KB divergent diff under tight work budget.
    let big_old = "a".repeat(50_000);
    let big_new = "b".repeat(50_000);
    let opts = DiffOptions {
        max_work: 10_000,
        max_input_units: 1_000_000,
        ..DiffOptions::default()
    };
    let run = DiffEngine::new(opts).diff_with_status(&big_old, &big_new);
    assert_eq!(run.limited, Some(WorkLimitReason::WorkBudget));
    assert_eq!(diff_text1(&run.diffs), big_old);
    assert_eq!(diff_text2(&run.diffs), big_new);

    // 2. 20 KB periodic/repetitive shift ("ab"*10k vs "ba"*10k).
    let rep_old = "ab".repeat(10_000);
    let rep_new = "ba".repeat(10_000);
    let run2 = DiffEngine::new(DiffOptions::default()).diff_with_status(&rep_old, &rep_new);
    assert_eq!(diff_text1(&run2.diffs), rep_old);
    assert_eq!(diff_text2(&run2.diffs), rep_new);

    // 3. 20,000-line document diff: proves linear-space Myers line-mode never OOMs.
    let mut lines_old = String::with_capacity(220_000);
    let mut lines_new = String::with_capacity(220_000);
    for i in 0..20_000 {
        lines_old.push_str(&format!("line-{i:05}\n"));
        if i % 500 == 0 {
            lines_new.push_str(&format!("LINE-{i:05}!\n"));
        } else {
            lines_new.push_str(&format!("line-{i:05}\n"));
        }
    }
    let run3 = DiffEngine::new(DiffOptions::default()).diff_with_status(&lines_old, &lines_new);
    assert_eq!(diff_text1(&run3.diffs), lines_old);
    assert_eq!(diff_text2(&run3.diffs), lines_new);

    // 4. ResourcePolicy::Strict caps inputs automatically.
    let strict = DiffOptions {
        policy: ResourcePolicy::Strict,
        max_input_units: 10_000_000,
        ..DiffOptions::default()
    };
    let run4 = DiffEngine::new(strict).diff_with_status(&lines_old, &lines_new);
    assert_eq!(run4.limited, Some(WorkLimitReason::InputLimit));

    // 5. Large identical patch roundtrip.
    let patches = patch_make(&big_old, &big_old, DiffOptions::default());
    let applied = patch_apply(&patches, &big_old, MatchOptions::default()).unwrap();
    assert_eq!(applied.text, big_old);
}
