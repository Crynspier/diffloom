# Architecture

Diffloom core (`crates/diffloom-core`) is organized into focused modules with zero runtime dependencies and `#![forbid(unsafe_code)]`:

```text
crates/diffloom-core/src/
├── lib.rs       # Public API surface & Send+Sync compile-time assertions
├── types.rs     # Diff, Patch, ApplyResult, Options, Modes, Profiles, Policies, Requests
├── error.rs     # ErrorKind, CoreError, PatchParseError, PatchApplyError
├── budget.rs    # Unified Budget (work steps + deadline_ms + CancelToken)
├── sequence.rs  # Generic Unit trait (char / u16 / u8 / u32) & UTF-16 boundary helpers
├── diff.rs      # Prefix/suffix, containment, half-match, line-mode Myers, linear-space Myers bisect
├── cleanup.rs   # DMP cleanup_merge, cleanup_semantic, cleanup_semantic_lossless, cleanup_efficiency
├── matching.rs  # Exact DMP Bitap (<= max_bits, up to 64) + Levenshtein window fallback
├── patch.rs     # patch_make, patch_add_context, patch_split_max, DMP wire format, fuzzy patch_apply
└── compat.rs    # DMP tuple adapters, diff_text1/2, diff_levenshtein, diff_xindex, delta, pretty HTML
```

## Pipeline

```text
effective_limits(ResourcePolicy)
  -> sequence selection (Scalar vs UTF-16 via CompatProfile)
  -> prefix/suffix -> containment -> single-unit -> half-match? -> line-mode Myers? -> Myers bisect (O(N+M))
  -> cleanup(none | merge | semantic | semantic-lossless | efficiency)
```

`DiffMode::Exact` disables half-match and line-mode heuristics to produce a shortest edit script (within budget).
`diffloom-cli`, `diffloom-ffi`, `bindings/wasm`, and `bindings/python` are thin consumers of `diffloom-core`.
