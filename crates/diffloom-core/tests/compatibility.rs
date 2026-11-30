use diffloom_core::{patch_make, patch_to_text, DiffEngine, DiffOptions};

#[test]
fn compatibility_golden_vectors() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../compat/fixtures");
    let patch = std::fs::read_to_string(format!("{dir}/standard-ascii.patch")).unwrap();
    assert!(patch.contains("@@"));
    let patches = patch_make("abc", "axc", DiffOptions::default());
    assert_eq!(patch_to_text(&patches), "@@ -1,3 +1,3 @@\n a\n-b\n+x\n c\n");
    let diffs = DiffEngine::new(DiffOptions::default()).diff("Hello world", "Hello Diffloom");
    assert!(!diffs.is_empty());
}
