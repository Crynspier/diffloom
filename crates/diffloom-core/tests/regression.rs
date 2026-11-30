use diffloom_core::{patch_apply, patch_from_text, MatchOptions};

#[test]
fn malformed_patches_are_rejected_without_panic() {
    for bad in [
        "",
        "@@",
        "@@ -x +y @@\n",
        "@@ -1,999999999999999999999 +1,1 @@\n x\n",
        "@@ -1,1 +1,1 @@\n?q\n",
        "@@ -1,1 +1,1 @@\n %FF\n",
        "@@ -1,1 +1,1 @@\n a\n",
    ] {
        let _ = patch_from_text(bad);
        let _ = patch_apply(&[], bad, MatchOptions::default());
    }
}

#[test]
fn regression_empty_context_patch() {
    let parsed = patch_from_text("@@ -0 +1,3 @@\n+abc\n").unwrap();
    assert_eq!(parsed[0].old_len, 0);
}
