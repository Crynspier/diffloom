use diffloom_core::{
    bitap_match, count_units, profile_len, CleanupMode, CompatProfile, DiffEngine, DiffMode,
    DiffOptions, DivergenceKind, MatchOptions, SequenceModel, COMPAT_CONTRACT_VERSION,
};

#[test]
fn modes_reconstruct() {
    for mode in [DiffMode::Native, DiffMode::DmpCompatible, DiffMode::Exact] {
        for cleanup in [
            CleanupMode::None,
            CleanupMode::Merge,
            CleanupMode::Semantic,
            CleanupMode::SemanticLossless,
            CleanupMode::Efficiency,
        ] {
            let opts = DiffOptions {
                mode,
                cleanup,
                ..DiffOptions::default()
            };
            for (old, new) in [("abc", "abd"), ("hello", "hullo"), ("", "x"), ("x", "")] {
                let diffs = DiffEngine::new(opts).diff(old, new);
                let mut cursor = 0usize;
                let mut out = String::new();
                for d in &diffs {
                    match d.operation {
                        diffloom_core::Operation::Equal => {
                            out.push_str(&d.text);
                            cursor += d.text.chars().count();
                        }
                        diffloom_core::Operation::Delete => cursor += d.text.chars().count(),
                        diffloom_core::Operation::Insert => out.push_str(&d.text),
                    }
                }
                assert_eq!(cursor, old.chars().count(), "{mode:?}/{cleanup:?}");
                assert_eq!(out, new, "{mode:?}/{cleanup:?}");
            }
        }
    }
}

#[test]
fn bitap_and_main_agree_on_exact() {
    let opts = MatchOptions::default();
    assert_eq!(bitap_match("hello brave world", "brave", 0, opts), Some(6));
    assert_eq!(
        diffloom_core::match_main("hello brave world", "brave", 0, opts),
        Some(6)
    );
}

#[test]
fn sequence_models_differ_on_emoji() {
    let s = "a\u{1F600}b";
    assert_eq!(diffloom_core::scalar_len(s), 3);
    assert_eq!(diffloom_core::utf16_len(s), 4);
    assert_eq!(count_units(s, SequenceModel::Bytes), s.len());
    assert_eq!(profile_len(s, CompatProfile::DmpJavaScript), 4);
    assert_eq!(profile_len(s, CompatProfile::CanonicalDiffloom), 3);
    assert_eq!(COMPAT_CONTRACT_VERSION, "DMP-COMPATIBILITY-V1");
    assert_eq!(DivergenceKind::Equivalent.name(), "equivalent");
}

#[test]
fn deadline_zero_means_no_deadline() {
    let opts = DiffOptions {
        deadline_ms: 0,
        ..DiffOptions::default()
    };
    assert!(!DiffEngine::new(opts).diff("abc", "abd").is_empty());
}
