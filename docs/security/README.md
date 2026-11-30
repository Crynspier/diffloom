# Security Engineering

Security review focuses on bounded work, safe memory ownership across FFI boundaries, and strict handling of malformed inputs.

## Core Resource & Input Controls

- **Bounded execution**: `diffloom-core` constrains diff search with work budgets, input/output limits, optional `deadline_ms`, and cooperative `CancelToken` cancellation. `ResourcePolicy::Strict` enforces tight defaults (`250,000` work units, `10,000` diffs, `65,536` input units) for untrusted inputs.
- **Match & patch hardening**: Match search is bounded by candidate distance and work budget; patch parsing validates syntax and declared lengths before application.
- **Memory safety**: `diffloom-core` enforces `#![forbid(unsafe_code)]`.

## FFI Ownership Rules (`diffloom-ffi`)

- **Owned strings (`char *`)**: Every non-null heap-allocated string returned by `diffloom_diff`, `diffloom_diff_json`, `diffloom_patch_make`, `diffloom_patch_apply`, `diffloom_patch_apply_json`, `diffloom_match`, `diffloom_inspect`, and `diffloom_diff_handle_text` must be released exactly once with `diffloom_free_string()`.
- **Borrowed error string (`const char *`)**: `diffloom_last_error()` returns a thread-local borrowed pointer owned by Diffloom. **Never** pass it to `diffloom_free_string()`.
- **Opaque handles (`DiffloomDiff *`)**: Handles returned by `diffloom_diff_handle_new()` must be released exactly once with `diffloom_diff_handle_free()`.
- **Boundary hardening**: `diffloom-ffi` rejects null and invalid UTF-8 inputs and catches Rust panics at the FFI boundary.

## Related Documentation

- [Resource Envelopes](ENVELOPES.md)
- [SECURITY.md](../../SECURITY.md)
