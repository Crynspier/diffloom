# Public API

All Rust examples are compiled and executed in CI (`cargo run -p diffloom-core --example basic` and the `fresh-consumer` job).

```rust
let engine = diffloom_core::DiffEngine::new(diffloom_core::DiffOptions::default());
let diffs = engine.diff("hello", "hullo");
let patch = diffloom_core::patch_make("hello", "hullo", diffloom_core::DiffOptions::default());
let text = diffloom_core::patch_to_text(&patch);
let parsed = diffloom_core::patch_from_text(&text).unwrap();
let result = diffloom_core::patch_apply(&parsed, "hello", diffloom_core::MatchOptions::default()).unwrap();
assert_eq!(result.text, "hullo");
```

## Core (`diffloom-core`)

`DiffEngine` produces normalized `Operation::{Delete, Insert, Equal}` diffs with no empty chunks.

### `DiffOptions`
- `max_work`, `max_diffs`, `max_input_units`
- `policy: ResourcePolicy::{Unlimited, Bounded, Strict}` (`Strict` clamps caps to `250k` work / `10k` diffs / `65,536` units)
- `mode: DiffMode::{Native, DmpCompatible, Exact}` (`Exact` disables half-match and line-mode heuristics)
- `cleanup: CleanupMode::{None, Merge, Semantic, SemanticLossless, Efficiency}` (`edit_cost` controls efficiency cleanup)
- `deadline_ms` (`0` = none)
- `use_half_match`, `use_line_mode`
- `profile: CompatProfile::{CanonicalDiffloom, DmpPython, DmpJavaScript, DmpJava, DmpCpp}` (`DmpJavaScript`/`DmpJava` execute in UTF-16 code units)

### Requests & Cancellation
- `DiffRequest::execute()`, `MatchRequest::execute()`, `PatchApplyRequest::execute()` each honor `cancel: Option<CancelToken>` across Myers bisect, line-mode, half-match, Bitap, Levenshtein, and fuzzy patch application.
- Raw UTF-16 APIs: `diff_utf16` and `match_utf16`.

### Matching (`MatchOptions`)
- `threshold`, `distance`, `max_work`, `max_input_units`, `max_bits` (default `32`, max `64`), `policy`, `profile`.
- `match_main` uses Google DMP Bitap for patterns `<= max_bits` and bounded Levenshtein windows for longer patterns.

### Patching (`PatchOptions`, `PatchParseOptions`)
- `patch_make`, `patch_make_with_options`, `patch_make_from_diffs`, `patch_add_context`, `patch_split_max`
- `patch_to_text` (DMP `encodeURI` + literal spaces), `patch_from_text`, `patch_from_text_with_options`
- `patch_apply`, `patch_apply_with_options` (boundary padding, `patch_split_max`, diff-based fuzzy splicing, `delete_threshold`)

### Compatibility Helpers
- `diffs_to_dmp_tuples`, `diffs_from_dmp_tuples`, `diff_text1`, `diff_text2`, `diff_levenshtein`, `diff_xindex`, `diff_to_delta`, `diff_from_delta`, `diff_pretty_html`
- `cleanup_merge`, `cleanup_semantic`, `cleanup_semantic_lossless`, `cleanup_efficiency`, `common_overlap`, `semantic_score`
- `scalar_len`, `utf16_len`, `byte_len`, `count_units`, `profile_len`, `compatibility_matrix_row`, `COMPAT_CONTRACT_VERSION`

## C ABI (`diffloom-ffi` / `include/diffloom.h`, ABI v3)

- `diffloom_abi_version`, `diffloom_last_error` (thread-local borrowed pointer; do not free)
- Opaque handle: `diffloom_diff_handle_new`, `diffloom_diff_handle_len`, `diffloom_diff_handle_op`, `diffloom_diff_handle_text`, `diffloom_diff_handle_free`
- String functions (free with `diffloom_free_string`): `diffloom_diff`, `diffloom_diff_json`, `diffloom_patch_make`, `diffloom_patch_apply`, `diffloom_patch_apply_json`, `diffloom_match`, `diffloom_inspect`
- Uses `<stddef.h>` `size_t` and `<stdint.h>` `uint64_t` for cross-platform ABI stability (including Windows LLP64).
