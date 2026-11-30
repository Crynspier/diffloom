# Diffloom

[![Crates.io](https://img.shields.io/crates/v/diffloom-core.svg)](https://crates.io/crates/diffloom-core)
[![Docs.rs](https://docs.rs/diffloom-core/badge.svg)](https://docs.rs/diffloom-core)
[![CI](https://github.com/Crynspier/diffloom/actions/workflows/ci.yml/badge.svg)](https://github.com/Crynspier/diffloom/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE)
[![MSRV 1.82](https://img.shields.io/badge/MSRV-1.82-orange.svg)](rust-toolchain.toml)
[![Unsafe Forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen.svg)](crates/diffloom-core/src/lib.rs)

**A modern, compatibility-first diff, approximate match, and fuzzy patch engine.**

Diffloom is a compact, zero-dependency Rust core (`#![forbid(unsafe_code)]`) that modernizes the Diff Match Patch ecosystem. It preserves DMP wire-format patch interoperability and Bitap/cleanup semantics while adding linear-space Myers bisect, deterministic work budgets, cooperative cancellation, strict DoS policies, UTF-16 and Unicode-scalar profiles, and first-class **Rust**, **C ABI v3**, **WebAssembly/JS**, and **Python** bindings from a single core.

---

## Why Diffloom?

| Capability | Diffloom | Historical DMP | General Rust Diff Crates |
|---|---|---|---|
| **DMP Wire Format & Fuzzy Patch Apply** | Yes (`encodeURI` + literal spaces, `delete_threshold`) | Yes | Diff only |
| **Deterministic Resource & DoS Safety** | `max_work` + `ResourcePolicy::Strict` + `CancelToken` | Wall-clock timeout only | Limited / none |
| **Memory Profile** | `O(N + M)` Myers bisect + `u32` line-ID mode | `u16` line cap (65k) | Varies |
| **Unicode Models** | Explicit Scalar **and** UTF-16 (`DmpJavaScript`/`DmpJava`) | Diverges per port | Rust slices |
| **Multi-Language Bindings** | Rust, C ABI v3, WASM/JS (~151 KiB), Python | 8 archived ports | Rust only |
| **Runtime Dependencies (`diffloom-core`)** | **0** (`std` only) | 0 | 0–few |

---

## Quick Start

### Rust

Add `diffloom-core` to your `Cargo.toml`:

```toml
[dependencies]
diffloom-core = "0.2"
```

```rust
use diffloom_core::{
    patch_apply, patch_from_text, patch_make, patch_to_text, DiffEngine, DiffOptions, MatchOptions,
};

let engine = DiffEngine::new(DiffOptions::default());
let diffs = engine.diff("hello world", "hello brave world");

let patches = patch_make("hello world", "hello brave world", DiffOptions::default());
let wire = patch_to_text(&patches);
let parsed = patch_from_text(&wire).unwrap();
let result = patch_apply(&parsed, "hello world", MatchOptions::default()).unwrap();

assert_eq!(result.text, "hello brave world");
assert!(result.applied.iter().all(|ok| *ok));
```

#### Budgets, Policies & Cooperative Cancellation

```rust
use diffloom_core::{CancelToken, DiffMode, DiffOptions, DiffRequest, ResourcePolicy};

let cancel = CancelToken::new();
let run = DiffRequest {
    old: "The quick brown fox",
    new: "The quick red fox",
    options: DiffOptions {
        mode: DiffMode::DmpCompatible,
        policy: ResourcePolicy::Strict,
        deadline_ms: 50,
        ..DiffOptions::default()
    },
    cancel: Some(cancel),
}
.execute();
```

---

## CLI

```sh
cargo install diffloom
```

```sh
diffloom diff old.txt new.txt --mode=dmp --cleanup=semantic --format=text
diffloom patch make old.txt new.txt > change.patch
diffloom patch apply change.patch old.txt new.txt
diffloom patch inspect change.patch --format=json
diffloom match "hello brave world" "brave" 0 --bitap --profile=dmp-js
diffloom units "a😀b" --profile=dmp-js
diffloom compat
```

---

## Language Bindings

### JavaScript / WebAssembly (`bindings/wasm`)

Zero-dependency `wasm32-unknown-unknown` module (~151 KiB) using the UTF-16 `DmpJavaScript` profile so surrogate-pair offsets match JavaScript strings.

```js
import { loadDiffloom } from "./bindings/wasm/index.mjs";

const diffloom = await loadDiffloom();
const diffs = diffloom.diff("hello world", "hello brave world");
const pos = diffloom.matchMain("a😀b", "b", 0); // 3 (UTF-16 code units)
const patch = diffloom.patchMake("hello world", "hello brave world");
const applied = diffloom.patchApply(patch, "hello world");
```

### Python (`bindings/python`)

Typed Python 3.9+ binding backed by the thread-safe `diffloom-ffi` C ABI v3.

```python
import diffloom

diffs = diffloom.diff("hello world", "hello brave world")
pos = diffloom.match_main("hello brave world", "brave", 0)
patch = diffloom.patch_make("hello world", "hello brave world")
result = diffloom.patch_apply(patch, "hello world")
```

### C ABI v3 (`crates/diffloom-ffi` + `include/diffloom.h`)

Thread-local `diffloom_last_error()`, `catch_unwind` FFI boundary protection, fixed-width `size_t` / `uint64_t` signatures, and opaque `DiffloomDiff` handles:

```c
#include "diffloom.h"

char *patch = diffloom_patch_make("The quick brown fox", "The quick red fox");
char *out = diffloom_patch_apply(patch, "The quick brown fox");
diffloom_free_string(patch);
diffloom_free_string(out);
```

---

## Core Capabilities

- **Diff Engine:** Linear-space Myers divide-and-conquer bisect (`O(N + M)`), common prefix/suffix, containment, single-unit, half-match, and `u32` line-ID mode.
- **Cleanup Suite:** `cleanup_merge`, `cleanup_semantic`, `cleanup_semantic_lossless`, `cleanup_efficiency` (`edit_cost`), `common_overlap`, `semantic_score`.
- **Approximate Matching:** Google DMP Bitap (`max_bits` up to 64) with bounded Levenshtein window fallback.
- **Patch Pipeline:** `patch_make`, `patch_make_from_diffs`, `patch_add_context`, `patch_split_max`, `patch_to_text`, panic-free `patch_from_text`, and diff-based fuzzy `patch_apply`.
- **Profiles & Modes:** `DiffMode::{Native, DmpCompatible, Exact}` and `CompatProfile::{CanonicalDiffloom, DmpPython, DmpJavaScript, DmpJava, DmpCpp}`.
- **Safety & Concurrency:** `#![forbid(unsafe_code)]`, no global mutable state, `Send + Sync`, panic-free on untrusted UTF-8 and malformed patch/delta input. See [SECURITY.md](SECURITY.md) and [docs/security/ENVELOPES.md](docs/security/ENVELOPES.md).

---

## Documentation

- [Architecture](ARCHITECTURE.md)
- [Public API Reference](docs/spec/API.md)
- [Compatibility Contract (DMP-COMPATIBILITY-V1)](docs/spec/DMP-COMPATIBILITY-V1.md) & [Compatibility Matrix](docs/compatibility/MATRIX.md)
- [Migration Guide](docs/migration/MIGRATION.md)
- [Security Policy](SECURITY.md) & [Tested Envelopes](docs/security/ENVELOPES.md)

---

## Development & Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p compat-runner
cargo bench -p diffloom-core --bench basic
cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
node --test bindings/wasm/test.mjs
```

---

## License

Dual-licensed under [MIT](LICENSE) or [Apache-2.0](LICENSE) at your option.
