#![forbid(unsafe_code)]

//! Diffloom core: deterministic diff, approximate match, and patch engine.
//!
//! Native text uses Unicode scalar values, while compatibility profiles
//! (`CompatProfile::DmpJavaScript`, `CompatProfile::DmpJava`) operate in UTF-16
//! code units. Patch serialization follows the Diff Match Patch wire format.

mod budget;
mod cleanup;
mod compat;
mod diff;
mod error;
mod matching;
mod patch;
mod sequence;
mod types;

/// C ABI version. Bump only on breaking changes to `include/diffloom.h`.
pub const ABI_VERSION: i32 = 3;

pub use cleanup::{
    cleanup_efficiency, cleanup_merge, cleanup_semantic, cleanup_semantic_lossless, common_overlap,
    merge_diffs_with, semantic_cleanup_with, semantic_score,
};
pub use compat::{
    compatibility_matrix_row, diff_from_delta, diff_levenshtein, diff_pretty_html, diff_text1,
    diff_text2, diff_to_delta, diff_xindex, diffs_from_dmp_tuples, diffs_to_dmp_tuples,
    COMPAT_CONTRACT_VERSION, DMP_DELETE, DMP_EQUAL, DMP_INSERT,
};
pub use diff::{diff_utf16, DiffEngine};
pub use error::{CoreError, ErrorKind, InvalidDmpOperation, PatchApplyError, PatchParseError};
pub use matching::{
    bitap_match, bitap_match_with_cancel, match_main, match_main_with_cancel, match_utf16,
};
pub use patch::{
    patch_add_context, patch_apply, patch_apply_with_options, patch_from_text,
    patch_from_text_with_options, patch_make, patch_make_from_diffs, patch_make_with_options,
    patch_split_max, patch_to_text,
};
pub use sequence::{byte_len, count_units, profile_len, scalar_len, utf16_len};
pub use types::{
    ApplyResult, CancelToken, Cancellable, CleanupMode, CompatProfile, Diff, DiffMode, DiffOptions,
    DiffRequest, DiffRun, DivergenceKind, MatchOptions, MatchRequest, Operation, Patch,
    PatchApplyRequest, PatchOptions, PatchParseOptions, ResourcePolicy, SequenceModel, Utf16Diff,
    WorkLimitReason,
};

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<DiffEngine>();
    assert_send_sync::<DiffOptions>();
    assert_send_sync::<MatchOptions>();
    assert_send_sync::<PatchOptions>();
    assert_send_sync::<CancelToken>();
};

#[cfg(test)]
mod tests {
    use super::*;

    fn reconstruct(diffs: &[Diff], old: &str) -> String {
        let mut out = String::new();
        let mut cursor = 0usize;
        let old_chars: Vec<char> = old.chars().collect();
        for diff in diffs {
            match diff.operation {
                Operation::Equal => {
                    let want: Vec<char> = diff.text.chars().collect();
                    let got = &old_chars[cursor..(cursor + want.len()).min(old_chars.len())];
                    assert_eq!(got, want.as_slice(), "equal mismatch in {diffs:?}");
                    out.push_str(&diff.text);
                    cursor += want.len();
                }
                Operation::Delete => {
                    let want: Vec<char> = diff.text.chars().collect();
                    let got = &old_chars[cursor..(cursor + want.len()).min(old_chars.len())];
                    assert_eq!(
                        got,
                        want.as_slice(),
                        "delete mismatch in {diffs:?} against {old:?}"
                    );
                    cursor += want.len();
                }
                Operation::Insert => out.push_str(&diff.text),
            }
        }
        assert_eq!(
            cursor,
            old_chars.len(),
            "cursor in {diffs:?} against {old:?}"
        );
        out
    }

    #[test]
    fn diff_reconstructs_target() {
        let old = "The quick brown fox.";
        let new = "The fast brown fox!";
        let diffs = DiffEngine::default().diff(old, new);
        assert_eq!(reconstruct(&diffs, old), new);
    }

    #[test]
    fn empty_inputs() {
        assert!(DiffEngine::default().diff("", "").is_empty());
        assert_eq!(
            DiffEngine::default().diff("", "abc"),
            vec![Diff::new(Operation::Insert, "abc")]
        );
        assert_eq!(
            DiffEngine::default().diff("abc", ""),
            vec![Diff::new(Operation::Delete, "abc")]
        );
    }

    #[test]
    fn unicode_is_scalar_safe() {
        let old = "zażółć 😀";
        let new = "zażółć 😎";
        let diffs = DiffEngine::default().diff(old, new);
        assert_eq!(reconstruct(&diffs, old), new);
    }

    #[test]
    fn utf16_profile_preserves_surrogate_positions_and_diffs() {
        let old = "a😀b";
        let new = "a😎b";
        let js_opts = MatchOptions {
            profile: CompatProfile::DmpJavaScript,
            ..MatchOptions::default()
        };
        assert_eq!(match_main(old, "b", 0, MatchOptions::default()), Some(2));
        assert_eq!(match_main(old, "b", 0, js_opts), Some(3));

        let old_u16: Vec<u16> = old.encode_utf16().collect();
        let new_u16: Vec<u16> = new.encode_utf16().collect();
        let (u16_diffs, limited) = diff_utf16(&old_u16, &new_u16, DiffOptions::default(), None);
        assert!(limited.is_none());
        // High surrogate 0xD83D is shared in raw UTF-16 mode (matching Google DMP-JS).
        assert_eq!(u16_diffs[0].operation, Operation::Equal);
        assert_eq!(u16_diffs[0].units, vec![b'a' as u16, 0xD83D]);

        // String-returning API with DmpJavaScript profile stays valid UTF-8 and reconstructs.
        let diffs = DiffEngine::new(DiffOptions {
            profile: CompatProfile::DmpJavaScript,
            ..DiffOptions::default()
        })
        .diff(old, new);
        assert_eq!(reconstruct(&diffs, old), new);
    }

    #[test]
    fn match_exact_approximate_and_negative() {
        let options = MatchOptions::default();
        assert_eq!(
            match_main("hello brave world", "brave", 0, options),
            Some(6)
        );
        assert_eq!(match_main("hello brve world", "brave", 6, options), Some(6));
        // Unrelated strings must NEVER falsely match!
        assert_eq!(bitap_match("zzzzzzzzzz", "abcde", 0, options), None);
        assert_eq!(match_main("zzzzzzzzzz", "abcde", 0, options), None);
        assert_eq!(
            bitap_match("The quick brown fox", "zyxwvut", 0, options),
            None
        );
    }

    #[test]
    fn patch_roundtrip_and_literal_spaces() {
        let old = "alpha beta gamma";
        let new = "alpha brave beta gamma!";
        let patches = patch_make(old, new, DiffOptions::default());
        let text = patch_to_text(&patches);
        assert!(
            text.contains(' ') && !text.contains("%20"),
            "DMP wire format keeps literal spaces: {text:?}"
        );
        let parsed = patch_from_text(&text).unwrap();
        let result = patch_apply(&parsed, old, MatchOptions::default()).unwrap();
        assert!(result.applied.iter().all(|x| *x));
        assert_eq!(result.text, new);
    }

    #[test]
    fn fuzzy_patch_preserves_nearby_changes_and_rejects_unrelated() {
        let old = "The quick brown fox jumps over the lazy dog.";
        let new = "The quick red fox jumps over the lazy dog.";
        let patches = patch_make(old, new, DiffOptions::default());

        // Slightly edited target preserves concurrent modification.
        let modified = "The quick brown fox leaps over the lazy dog.";
        let applied = patch_apply(&patches, modified, MatchOptions::default()).unwrap();
        assert!(applied.applied.iter().all(|x| *x));
        assert_eq!(applied.text, "The quick red fox leaps over the lazy dog.");

        // Completely unrelated text must fail cleanly without corrupting text.
        let unrelated = "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz";
        let rejected = patch_apply(&patches, unrelated, MatchOptions::default()).unwrap();
        assert!(rejected.applied.iter().all(|x| !x));
        assert_eq!(rejected.text, unrelated);
    }

    #[test]
    fn patch_split_max_bounds_large_hunks() {
        let old = "a".repeat(80);
        let new = "b".repeat(80);
        let mut patches = patch_make(&old, &new, DiffOptions::default());
        let opts = PatchOptions {
            max_bits: 32,
            ..PatchOptions::default()
        };
        patch_split_max(&mut patches, opts);
        assert!(patches.len() >= 2);
        let applied = patch_apply(&patches, &old, MatchOptions::default()).unwrap();
        assert_eq!(applied.text, new);
    }

    #[test]
    fn dmp_tuple_and_delta_roundtrips() {
        let diffs = DiffEngine::default().diff("abc def", "axc def!");
        let tuples = diffs_to_dmp_tuples(&diffs);
        let refs: Vec<(i8, &str)> = tuples
            .iter()
            .map(|(op, text)| (*op, text.as_str()))
            .collect();
        assert_eq!(diffs_from_dmp_tuples(&refs).unwrap(), diffs);
        assert!(diffs_from_dmp_tuples(&[(7, "x")]).is_err());

        let delta = diff_to_delta(&diffs);
        let back = diff_from_delta("abc def", &delta).unwrap();
        assert_eq!(diff_text2(&back), "axc def!");
        // Multi-byte UTF-8 leading char in delta must return Err, never panic.
        assert_eq!(diff_from_delta("abc", "😀1"), Err(ErrorKind::InvalidInput));
    }

    #[test]
    fn standard_ascii_patch_vector_matches_format() {
        let patches = patch_make("abc", "axc", DiffOptions::default());
        assert_eq!(patch_to_text(&patches), "@@ -1,3 +1,3 @@\n a\n-b\n+x\n c\n");
    }

    #[test]
    fn patch_parser_rejects_invalid_and_utf8_prefix_without_panic() {
        let bad = "@@ -1,3 +1,3 @@\n ab\n";
        assert!(matches!(
            patch_from_text(bad),
            Err(PatchParseError::InvalidLength)
        ));
        let emoji_prefix = "@@ -1,1 +1,1 @@\n😀\n";
        assert!(matches!(
            patch_from_text(emoji_prefix),
            Err(PatchParseError::InvalidDiffLine(_))
        ));
    }

    #[test]
    fn parser_empty_range_is_zero_length() {
        let parsed = patch_from_text("@@ -0 +1,3 @@\n+abc\n").unwrap();
        assert_eq!(parsed[0].old_start, 0);
        assert_eq!(parsed[0].old_len, 0);
        let parsed2 = patch_from_text("@@ -0,0 +1,3 @@\n+abc\n").unwrap();
        assert_eq!(parsed2[0].old_len, 0);
    }

    #[test]
    fn patch_parser_enforces_limits() {
        let options = PatchParseOptions {
            max_input_bytes: 4,
            ..PatchParseOptions::default()
        };
        assert!(matches!(
            patch_from_text_with_options("@@ -0 +1 @@\n+a\n", options),
            Err(PatchParseError::LimitExceeded)
        ));
    }

    #[test]
    fn match_input_limit_is_safe() {
        let options = MatchOptions {
            max_input_units: 2,
            ..MatchOptions::default()
        };
        assert_eq!(match_main("abc", "a", 0, options), None);
    }

    #[test]
    fn parser_line_limit_is_safe() {
        let options = PatchParseOptions {
            max_line_bytes: 2,
            ..PatchParseOptions::default()
        };
        assert!(matches!(
            patch_from_text_with_options("@@ -1 +1 @@\n+a\n", options),
            Err(PatchParseError::LimitExceeded)
        ));
    }

    #[test]
    fn work_budget_cancel_and_policy_are_enforced() {
        let options = DiffOptions {
            max_work: 1,
            ..DiffOptions::default()
        };
        let run = DiffEngine::new(options).diff_with_status("abcdefgh", "ijklmnop");
        assert_eq!(run.limited, Some(WorkLimitReason::WorkBudget));
        assert_eq!(reconstruct(&run.diffs, "abcdefgh"), "ijklmnop");

        // CancelToken actually cancels DiffRequest, MatchRequest, and PatchApplyRequest.
        let token = CancelToken::new();
        token.cancel();
        let req = DiffRequest {
            old: "abcdefgh",
            new: "ijklmnop",
            options: DiffOptions::default(),
            cancel: Some(token.clone()),
        };
        let run = req.execute();
        assert_eq!(run.limited, Some(WorkLimitReason::Cancelled));
        assert_eq!(reconstruct(&run.diffs, "abcdefgh"), "ijklmnop");

        let mreq = MatchRequest {
            text: "hello brave world",
            pattern: "brve",
            location: 0,
            options: MatchOptions::default(),
            cancel: Some(token.clone()),
        };
        assert_eq!(mreq.execute(), None);

        let patches = patch_make("abc", "axc", DiffOptions::default());
        let preq = PatchApplyRequest {
            patches,
            text: "abc",
            options: MatchOptions::default(),
            patch_options: PatchOptions::default(),
            cancel: Some(token),
        };
        assert_eq!(preq.execute(), Err(PatchApplyError::Cancelled));

        // ResourcePolicy::Strict clamps oversized input even when max_input_units is huge.
        let strict_opts = DiffOptions {
            policy: ResourcePolicy::Strict,
            max_input_units: 10_000_000,
            ..DiffOptions::default()
        };
        let huge = "a".repeat(70_000);
        let run_strict = DiffEngine::new(strict_opts).diff_with_status(&huge, "b");
        assert_eq!(run_strict.limited, Some(WorkLimitReason::InputLimit));
    }

    #[test]
    fn input_limit_is_safe() {
        let options = DiffOptions {
            max_input_units: 2,
            ..DiffOptions::default()
        };
        let run = DiffEngine::new(options).diff_with_status("abc", "xyz");
        assert_eq!(run.limited, Some(WorkLimitReason::InputLimit));
        assert_eq!(reconstruct(&run.diffs, "abc"), "xyz");
    }

    #[test]
    fn insertion_and_deletion_patches_roundtrip() {
        for (old, new) in [("", "abc"), ("abc", ""), ("abc", "abXYZc")] {
            let patches = patch_make(old, new, DiffOptions::default());
            let encoded = patch_to_text(&patches);
            let parsed = patch_from_text(&encoded).unwrap();
            let applied = patch_apply(&parsed, old, MatchOptions::default()).unwrap();
            assert!(applied.applied.iter().all(|value| *value));
            assert_eq!(applied.text, new);
        }
    }

    #[test]
    fn multiple_distant_patches_apply_in_order() {
        let old = "AAAAA middle text that is deliberately long BBBBB";
        let new = "ZZZZZ middle text that is deliberately long YYYYY";
        let patches = patch_make(old, new, DiffOptions::default());
        assert!(patches.len() >= 2);
        let applied = patch_apply(&patches, old, MatchOptions::default()).unwrap();
        assert!(applied.applied.iter().all(|value| *value));
        assert_eq!(applied.text, new);
    }

    #[test]
    fn exact_mode_matches_dp_edit_distance_oracle() {
        fn dp_edit_distance(a: &str, b: &str) -> usize {
            let ac: Vec<char> = a.chars().collect();
            let bc: Vec<char> = b.chars().collect();
            let mut dp = vec![vec![0usize; bc.len() + 1]; ac.len() + 1];
            for (i, row) in dp.iter_mut().enumerate() {
                row[0] = i;
            }
            for (j, cell) in dp[0].iter_mut().enumerate() {
                *cell = j;
            }
            for i in 1..=ac.len() {
                for j in 1..=bc.len() {
                    dp[i][j] = if ac[i - 1] == bc[j - 1] {
                        dp[i - 1][j - 1]
                    } else {
                        1 + dp[i - 1][j].min(dp[i][j - 1])
                    };
                }
            }
            dp[ac.len()][bc.len()]
        }

        let exact = DiffEngine::new(DiffOptions {
            mode: DiffMode::Exact,
            cleanup: CleanupMode::None,
            ..DiffOptions::default()
        });
        for (a, b) in [
            ("kitten", "sitting"),
            ("abcab", "babca"),
            ("xabcy", "aybcx"),
            ("aaabbb", "bbbaaa"),
            ("The quick brown fox", "The fast red dog"),
        ] {
            let diffs = exact.diff(a, b);
            assert_eq!(reconstruct(&diffs, a), b);
            let indel_cost: usize = diffs
                .iter()
                .filter(|d| d.operation != Operation::Equal)
                .map(|d| d.text.chars().count())
                .sum();
            assert_eq!(
                indel_cost,
                dp_edit_distance(a, b),
                "non-minimal for {a:?}->{b:?}"
            );
        }
    }

    #[test]
    fn exhaustive_small_roundtrips() {
        let alphabet = ['a', 'b'];
        for len_a in 0..=4 {
            for len_b in 0..=4 {
                let mut as_ = Vec::new();
                let mut bs_ = Vec::new();
                gen_strings(&alphabet, len_a, &mut as_, &mut Vec::new());
                gen_strings(&alphabet, len_b, &mut bs_, &mut Vec::new());
                for a in &as_ {
                    for b in &bs_ {
                        let old: String = a.iter().collect();
                        let new: String = b.iter().collect();
                        for cleanup in [
                            CleanupMode::None,
                            CleanupMode::Merge,
                            CleanupMode::Semantic,
                            CleanupMode::SemanticLossless,
                            CleanupMode::Efficiency,
                        ] {
                            let opts = DiffOptions {
                                cleanup,
                                ..DiffOptions::default()
                            };
                            let diffs = DiffEngine::new(opts).diff(&old, &new);
                            assert_eq!(
                                reconstruct(&diffs, &old),
                                new,
                                "recon {cleanup:?} {old:?}->{new:?}: {diffs:?}"
                            );
                            assert!(
                                diffs.iter().all(|d| !d.text.is_empty()),
                                "empty diff for {old:?}->{new:?}"
                            );
                        }
                        let patches = patch_make(&old, &new, DiffOptions::default());
                        let serialized = patch_to_text(&patches);
                        let parsed = patch_from_text(&serialized).unwrap();
                        let applied = patch_apply(&parsed, &old, MatchOptions::default()).unwrap();
                        assert_eq!(applied.text, new, "patch failed for {old:?} -> {new:?}");
                    }
                }
            }
        }
    }

    fn gen_strings(
        alphabet: &[char],
        len: usize,
        output: &mut Vec<Vec<char>>,
        current: &mut Vec<char>,
    ) {
        if current.len() == len {
            output.push(current.clone());
            return;
        }
        for ch in alphabet {
            current.push(*ch);
            gen_strings(alphabet, len, output, current);
            current.pop();
        }
    }
}
