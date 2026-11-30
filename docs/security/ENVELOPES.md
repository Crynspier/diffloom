# Tested envelopes

Inputs are accepted as UTF-8 `&str` (or `&[u16]` for raw UTF-16 APIs). Every public API is panic-free on hostile untrusted inputs (`tests/panic_free.rs`); invalid inputs return `None`, empty/bounded coarse output, or structured `Err(...)`.

```text
unit:            empty, single-char, ASCII swaps            -> exact
small:           exhaustive a/b len 0..=4 across 5 cleanups -> roundtrip + reconstruct
unicode:         BMP, emoji, surrogate pairs, combining     -> scalar & UTF-16 safe
large multiline: 20,000-line document diff                  -> O(N+M) linear-space Myers line-mode
adversarial:     50 KB a->b with max_work=10k               -> bounded coarse result
repetitive:      20 KB ab/ba periodic shift                 -> bounded, <0.5s debug
malformed patch: bad headers, UTF-8 emoji prefix, %FF, lies -> Err(PatchParseError), no panic
hostile match:   empty/oversize/MAX-location/unrelated      -> None, no panic
```

Recommendations: set `ResourcePolicy::Strict` for attacker-controlled inputs, cap request sizes at the HTTP/RPC boundary, and supply `DiffOptions::deadline_ms` + `CancelToken` via `DiffRequest` / `MatchRequest` / `PatchApplyRequest` for interactive budgets.
