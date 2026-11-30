# diffloom-python

Python 3.9+ binding (`diffloom`) for Diffloom, backed by the thread-safe `diffloom-ffi` C ABI v3 (`ctypes`).

## Build & Test

Requires Python 3.9+ and a Rust toolchain. Run from the repository root:

```sh
cargo build -p diffloom-ffi --release
PYTHONPATH=bindings/python python3 -m unittest discover -s bindings/python/tests -v
```

### Native Library Discovery

When importing `diffloom`, the loader locates `libdiffloom_ffi.so` (Linux), `libdiffloom_ffi.dylib` (macOS), or `diffloom_ffi.dll` (Windows) in this order:

1. Explicit path passed to the native loader
2. `DIFFLOOM_FFI_LIB` environment variable
3. Installed package directory (`diffloom/`)
4. `<repo_root>/target/release`
5. `<repo_root>/target/debug`

When installing with `pip install ./bindings/python` outside the repository tree, set `DIFFLOOM_FFI_LIB` to the compiled `diffloom-ffi` shared library (or place it alongside `diffloom/_native.py`).

## Usage

```python
import diffloom

diffs = diffloom.diff("hello world", "hello brave world")
pos = diffloom.match_main("hello brave world", "brave", 0)
patch = diffloom.patch_make("hello world", "hello brave world")
res = diffloom.patch_apply(patch, "hello world")
assert res.text == "hello brave world" and all(res.applied)
```

### Public API

- Constants: `DIFF_DELETE` (`-1`), `DIFF_EQUAL` (`0`), `DIFF_INSERT` (`1`)
- Types: `ApplyResult(text: str, applied: list[bool])`, `DiffloomError(RuntimeError)`
- Functions: `abi_version() -> int`, `diff(old, new)`, `match_main(text, pattern, location=0) -> int` (`-1` if not found), `patch_make(old, new) -> str`, `patch_apply(patch_text, input_text) -> ApplyResult` (raises `DiffloomError` on malformed patches), `patch_inspect(patch_text) -> str`

## License

Dual-licensed under `MIT OR Apache-2.0`.
