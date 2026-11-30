# diffloom-python

Python 3.9+ binding for Diffloom, backed by the thread-safe `diffloom-ffi` C ABI v3 (`ctypes`).

## Build & Test

```sh
cargo build -p diffloom-ffi --release
PYTHONPATH=bindings/python python3 -m unittest discover -s bindings/python/tests -v
```

## Usage

```python
import diffloom

diffs = diffloom.diff("hello world", "hello brave world")
pos = diffloom.match_main("hello brave world", "brave", 0)
patch = diffloom.patch_make("hello world", "hello brave world")
res = diffloom.patch_apply(patch, "hello world")
assert res.text == "hello brave world" and all(res.applied)
```
