# Architecture

Diffloom is organized into a zero-dependency Rust core with thin distribution and language-binding layers:

1. `diffloom-core` (`crates/diffloom-core`) owns all text semantics and correctness-sensitive diff, match, and patch algorithms with `#![forbid(unsafe_code)]` and zero non-std runtime dependencies.
2. `diffloom` (`crates/diffloom-cli`) re-exports `diffloom_core::*` as a convenience Rust library crate and provides the `diffloom` CLI binary for files and shell workflows.
3. `diffloom-ffi` (`crates/diffloom-ffi`) exposes a thread-safe C ABI v3 (`include/diffloom.h`) without leaking Rust data structures.
4. `bindings/wasm` (`diffloom-wasm`) compiles `diffloom-core` to WebAssembly with a Node ESM + TypeScript wrapper.
5. `bindings/python` (`diffloom`) wraps `diffloom-ffi` via `ctypes` for Python 3.9+.

See [ARCHITECTURE.md](../../ARCHITECTURE.md) for the full module layout and pipeline diagram, and [API.md](../spec/API.md) for the public API specification.
