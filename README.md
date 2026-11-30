# Diffloom

A modern, compatibility-first diff, match, and patch engine.

Diffloom provides a compact, zero-dependency Rust core (`#![forbid(unsafe_code)]`) for computing text diffs, locating approximate matches, and creating and applying patches, paired with a CLI, a thread-safe C ABI, a WebAssembly/JavaScript package, and a Python binding.

It exists because the historical Diff Match Patch family is fragmented and unmaintained: Diffloom preserves its wire-format patch interoperability and algorithmic semantics while adding deterministic work budgets, cooperative cancellation, strict resource policies, UTF-16 and Unicode-scalar profiles, and modern packaging.

```rust
let engine = diffloom_core::DiffEngine::new(diffloom_core::DiffOptions::default());
let diffs = engine.diff("hello world", "hello brave world");

let patch = diffloom_core::patch_make("hello world", "hello brave world", diffloom_core::DiffOptions::default());
let text = diffloom_core::patch_to_text(&patch);
let parsed = diffloom_core::patch_from_text(&text).unwrap();
let result = diffloom_core::patch_apply(&parsed, "hello world", diffloom_core::MatchOptions::default()).unwrap();
assert_eq!(result.text, "hello brave world");
```

## Features

- Linear-space Myers divide-and-conquer bisect (`O(N + M)` memory) for both character/UTF-16 sequences and `u32` line-ID mode.
- Common prefix/suffix, containment, single-unit, half-match, and line-mode accelerations.
- Full Google DMP cleanup suite: `cleanup_merge`, `cleanup_semantic`, `cleanup_semantic_lossless`, `cleanup_efficiency`.
- Wired modes: `DiffMode::{Native, DmpCompatible, Exact}`; profiles: `CanonicalDiffloom`, `DmpPython`, `DmpJavaScript` (UTF-16), `DmpJava` (UTF-16), `DmpCpp`.
- Exact Google DMP Bitap approximate matching (`<= max_bits`, up to 64 bits) with bounded Levenshtein fallback for longer patterns.
- Deterministic work budgets (`max_work`), deadlines (`deadline_ms`), cooperative `CancelToken`, and enforced `ResourcePolicy::{Strict, Bounded, Unlimited}`.
- Full DMP patch pipeline: `patch_make`, `patch_make_from_diffs`, `patch_add_context`, `patch_split_max`, `patch_to_text` (`encodeURI` + literal spaces), panic-free `patch_from_text`, and diff-based fuzzy `patch_apply` with `delete_threshold`.
- Provenance-pinned compatibility oracle (`compat/reference`) and executable `compat-runner`.
- Thin CLI (`diffloom`), thread-safe C ABI v3 (`diffloom-ffi` + `include/diffloom.h`), WebAssembly/JS (`bindings/wasm`), and Python (`bindings/python`).

## Bindings

- **Rust:** `crates/diffloom-core` (zero runtime dependencies, `#![forbid(unsafe_code)]`).
- **C ABI:** `crates/diffloom-ffi` + `include/diffloom.h` (ABI v3, `size_t`/`uint64_t`, thread-local `diffloom_last_error`, `catch_unwind` boundary protection, opaque `DiffloomDiff` handle).
- **JavaScript / WASM:** `bindings/wasm` (`diffloom-wasm` compiled to `wasm32-unknown-unknown` + ESM/TypeScript wrapper using the UTF-16 `DmpJavaScript` profile).
- **Python:** `bindings/python` (typed Python 3.9+ package backed by `diffloom_ffi` C ABI).

## CLI

```sh
diffloom diff old.txt new.txt --mode=dmp --cleanup=semantic --profile=canonical --policy=bounded --format=text
diffloom patch make old.txt new.txt > change.patch
diffloom patch apply change.patch old.txt new.txt
diffloom patch inspect change.patch --format=json
diffloom match "hello brave world" "brave" 0 --bitap --profile=dmp-js
diffloom units "a😀b" --profile=dmp-js
diffloom compat
```

## Safety

- `diffloom-core` forbids `unsafe`, holds no global mutable state, and is `Send + Sync`.
- All public APIs are panic-free on untrusted UTF-8 and malformed patch/delta inputs (verified by `tests/panic_free.rs` and `fuzz/`).
- `diffloom-ffi` uses thread-local error storage (`diffloom_last_error`), catches Rust panics at the C boundary, and uses fixed-width `size_t`/`uint64_t` types.
- See [SECURITY.md](SECURITY.md) and [docs/security/ENVELOPES.md](docs/security/ENVELOPES.md).

## Development

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p compat-runner
cargo bench -p diffloom-core --bench basic
cargo run -p diffloom-core --example basic
cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
node --test bindings/wasm/test.mjs
```
