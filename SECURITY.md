# Security

Diffloom accepts untrusted text and patch data. The principal risks are CPU and memory exhaustion, malformed patch input, and FFI misuse.

## Supported versions

```text
0.2.x: supported (current development line)
0.1.x: unsupported, upgrade recommended
```

Security fixes land on the current development line. If you are pinned to
an older line, upgrade; backports are provided only for severe issues.

## Controls

- Core code forbids unsafe Rust.
- Diffing has a configurable work budget and maximum operation count.
- Matching has bounded search distance and work budget.
- Patch parsing validates syntax, percent encoding, and declared lengths.
- Patch application reports a result for every patch and never silently treats a failed match as success.
- The C ABI rejects null pointers and invalid UTF-8, stores last error in `thread_local!` storage, catches panics at the FFI boundary, uses fixed-width `size_t`/`uint64_t` integer types, and exposes explicit free functions.

Resource policy: every public entry point enforces `ResourcePolicy::{Unlimited, Bounded, Strict}` (`Strict` clamps caps to 250k work / 10k diffs / 65,536 units).
Cancellation is cooperative: `deadline_ms`, `max_work`, and `CancelToken::cancelled()` are threaded across Myers bisect, line-mode, half-match, Bitap, Levenshtein, and fuzzy patch application via `DiffRequest::execute()`, `MatchRequest::execute()`, and `PatchApplyRequest::execute()`; no async runtime is embedded.

Thread safety: the core holds no global mutable state. `DiffEngine`,
`DiffOptions`, `MatchOptions`, `PatchOptions` and `CancelToken` are
`Send + Sync`; independent instances may be used concurrently.

Tested envelopes (see `docs/security/ENVELOPES.md`): unit/small inputs,
50 KB adversarial diffs under tight budgets, 20 KB repetitive inputs,
malformed patch rejection without panic. Larger inputs are accepted but
callers should set explicit budgets.

Applications should also cap request sizes and the number of patches processed in a single request.

## Reporting

Please report security issues privately to the repository owner. Include a minimal reproducer, affected version, impact, and required input conditions.
