use diffloom_core::{
    patch_apply, patch_from_text, patch_make, patch_to_text, CancelToken, Cancellable, DiffEngine,
    DiffOptions, ErrorKind, MatchOptions, Operation, ResourcePolicy,
};

fn apply_diffs(old: &str, diffs: &[diffloom_core::Diff]) -> String {
    let old_chars: Vec<char> = old.chars().collect();
    let mut cursor = 0usize;
    let mut out = String::new();

    for diff in diffs {
        match diff.operation {
            Operation::Equal => {
                let len = diff.text.chars().count();
                assert_eq!(
                    &old_chars[cursor..cursor + len],
                    &diff.text.chars().collect::<Vec<_>>()
                );
                cursor += len;
                out.push_str(&diff.text);
            }
            Operation::Delete => cursor += diff.text.chars().count(),
            Operation::Insert => out.push_str(&diff.text),
        }
    }

    assert_eq!(cursor, old_chars.len());
    out
}

#[test]
fn representative_invariants_hold() {
    let cases = [
        ("", "hello"),
        ("hello", ""),
        ("hello world", "hello brave world"),
        ("The quick brown fox", "The quick red fox"),
        ("zažółć gęślą", "zażółć gęślą!"),
        ("abcabcabc", "xbcabcabz"),
    ];

    for (old, new) in cases {
        let diffs = DiffEngine::new(DiffOptions::default()).diff(old, new);
        assert_eq!(apply_diffs(old, &diffs), new);

        let patches = patch_make(old, new, DiffOptions::default());
        let serialized = patch_to_text(&patches);
        let parsed = patch_from_text(&serialized).expect("generated patch must parse");
        let applied = patch_apply(&parsed, old, MatchOptions::default())
            .expect("patch application must not fail");
        assert!(applied.applied.iter().all(|value| *value));
        assert_eq!(applied.text, new);
    }
}

#[test]
fn independent_oracle_reconstruction() {
    // Independent validator: does NOT reuse Diffloom internals.
    fn oracle_apply(old: &str, diffs: &[diffloom_core::Diff]) -> Option<String> {
        let old_chars: Vec<char> = old.chars().collect();
        let mut cursor = 0usize;
        let mut out = String::new();
        for d in diffs {
            match d.operation {
                Operation::Equal => {
                    let want: Vec<char> = d.text.chars().collect();
                    if old_chars.get(cursor..cursor + want.len())? != want.as_slice() {
                        return None;
                    }
                    cursor += want.len();
                    out.push_str(&d.text);
                }
                Operation::Delete => {
                    let want: Vec<char> = d.text.chars().collect();
                    if old_chars.get(cursor..cursor + want.len())? != want.as_slice() {
                        return None;
                    }
                    cursor += want.len();
                }
                Operation::Insert => out.push_str(&d.text),
            }
        }
        if cursor != old_chars.len() {
            return None;
        }
        Some(out)
    }

    for (old, new) in [("abc", "abd"), ("kitten", "sitting"), ("", "x")] {
        let diffs = DiffEngine::new(DiffOptions::default()).diff(old, new);
        assert_eq!(oracle_apply(old, &diffs).as_deref(), Some(new));
    }
}

#[test]
fn error_taxonomy_and_policy_surface() {
    assert_eq!(ErrorKind::InvalidPatch.to_string(), "invalid patch");
    assert_eq!(ErrorKind::InvalidInput.to_string(), "invalid input");
    assert_eq!(
        ErrorKind::ResourceLimitExceeded.to_string(),
        "resource limit exceeded"
    );
    assert_eq!(
        ErrorKind::CompatibilityError.to_string(),
        "compatibility error"
    );
    assert_eq!(
        ErrorKind::UnsupportedOperation.to_string(),
        "unsupported operation"
    );
    assert_eq!(ResourcePolicy::default(), ResourcePolicy::Bounded);
    assert_eq!(DiffOptions::default().policy, ResourcePolicy::Bounded);
    let token = CancelToken::new();
    assert!(!token.cancelled());
    token.cancel();
    assert!(token.cancelled());
    assert!(!Cancellable::default().cancelled());
}
